use super::super::Rect;
use super::super::finder::{Field, Sheet};
use super::super::geom::{median, merge_intervals, quantile, union_all};
use super::super::text::{Ctx, Line, leader, lines_from, word_baseline};
use super::headings::{self, Names};
use super::refine::{self, Piece, figure, lettered, pieces, sum};
use super::{TableCell, TableNode, drop_empty_tracks};
use std::collections::{BTreeMap, HashMap};

pub const DITCH: usize = 36;
pub const DATA: usize = 24;
pub const SEAM: usize = 3 * DATA + 26;
pub const CROWN: usize = 4 * DATA + 12;

pub type Ditch = [f32; DITCH];
pub type Seam = [f32; SEAM];
pub type Crown = [f32; CROWN];

const FAR: f32 = 40.0;

struct Row {
    pieces: Vec<(f32, f32, Piece)>,
}

pub struct Part {
    pub words: Vec<u32>,
    pub bbox: Rect,
    pub from: usize,
    pub to: usize,
    figure: bool,
    year: bool,
}

pub struct Course {
    pub parts: Vec<Part>,
    pub bbox: Rect,
    baseline: f32,
}

pub struct Plan {
    pub tracks: Vec<(f32, f32)>,
    pub courses: Vec<Course>,
    bbox: Rect,
    size: f32,
    pitch: f32,
    middle: f32,
}

struct Valley {
    from: f32,
    to: f32,
    depth: usize,
    left: usize,
    right: usize,
}

fn valleys(rows: &[&Row], size: f32) -> Vec<Valley> {
    let mut edges: Vec<(f32, i32)> = Vec::new();
    for row in rows {
        for (start, end) in merge_intervals(row.pieces.iter().map(|p| (p.0, p.1)).collect(), 0.0) {
            edges.push((start, 1));
            edges.push((end, -1));
        }
    }
    edges.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
    let mut steps: Vec<(f32, f32, i32)> = Vec::new();
    let mut depth = 0;
    for pair in edges.windows(2) {
        depth += pair[0].1;
        if pair[1].0 - pair[0].0 > 0.05 {
            match steps.last_mut() {
                Some(last) if last.2 == depth => last.1 = pair[1].0,
                _ => steps.push((pair[0].0, pair[1].0, depth)),
            }
        }
    }
    while let Some(at) = (1..steps.len().saturating_sub(1)).find(|&i| {
        steps[i].1 - steps[i].0 < 0.3 * size
            && steps[i].2 < steps[i - 1].2
            && steps[i].2 < steps[i + 1].2
    }) {
        let raised = steps[at - 1].2.min(steps[at + 1].2);
        steps[at].2 = raised;
        if steps[at + 1].2 == raised {
            steps[at].1 = steps[at + 1].1;
            steps.remove(at + 1);
        }
        if steps[at - 1].2 == raised {
            steps[at - 1].1 = steps[at].1;
            steps.remove(at);
        }
    }
    let lows: Vec<usize> = (1..steps.len().saturating_sub(1))
        .filter(|&i| {
            steps[i].2 < steps[i - 1].2
                && steps[i].2 < steps[i + 1].2
                && steps[i].1 - steps[i].0 >= 0.3 * size
        })
        .collect();
    let peak =
        |from: usize, to: usize| steps[from..to].iter().map(|s| s.2).max().unwrap_or(0) as usize;
    lows.iter()
        .enumerate()
        .map(|(at, &i)| {
            let before = if at > 0 { lows[at - 1] + 1 } else { 0 };
            let after = lows.get(at + 1).copied().unwrap_or(steps.len());
            Valley {
                from: steps[i].0,
                to: steps[i].1,
                depth: steps[i].2.max(0) as usize,
                left: peak(before, i),
                right: peak(i + 1, after),
            }
        })
        .collect()
}

fn agreement(values: &[f32], size: f32) -> f32 {
    let most = values
        .iter()
        .map(|v| {
            values
                .iter()
                .filter(|o| (*v - **o).abs() < 0.3 * size)
                .count()
        })
        .max()
        .unwrap_or(0);
    share(most, values.len())
}

fn ditches(ctx: &Ctx, rows: &[&Row], valleys: &[Valley], size: f32) -> Vec<Ditch> {
    let count = rows.len();
    let left = rows
        .iter()
        .flat_map(|r| &r.pieces)
        .map(|p| p.0)
        .fold(f32::MAX, f32::min);
    let right = rows
        .iter()
        .flat_map(|r| &r.pieces)
        .map(|p| p.1)
        .fold(f32::MIN, f32::max);
    let kinds: Vec<Vec<bool>> = rows
        .iter()
        .map(|r| {
            r.pieces
                .iter()
                .map(|p| figure(ctx, &p.2) && !year(ctx, &p.2.words))
                .collect()
        })
        .collect();
    let chars = |piece: &Piece| -> usize {
        piece
            .words
            .iter()
            .map(|&id| ctx.word(id).text.chars().count())
            .sum()
    };
    let body = kinds
        .iter()
        .position(|k| k.iter().filter(|f| **f).count() * 2 >= k.len().max(2) - 1)
        .unwrap_or(count);
    let top = rows
        .iter()
        .flat_map(|r| &r.pieces)
        .map(|p| p.2.anchor.y)
        .fold(f32::MAX, f32::min);
    let bottom = rows
        .iter()
        .flat_map(|r| &r.pieces)
        .map(|p| p.2.anchor.bottom())
        .fold(f32::MIN, f32::max);
    let mut widths: Vec<f32> = valleys.iter().map(|v| v.to - v.from).collect();
    let middle = quantile(&mut widths, 0.5).max(0.1);
    let least = valleys.iter().map(|v| v.depth).min().unwrap_or(0);
    valleys
        .iter()
        .enumerate()
        .map(|(at, valley)| {
            let centre = (valley.from + valley.to) / 2.0;
            let (mut crossed, mut early, mut lone, mut numeric) = (0, 0, 0, 0);
            let mut places = 0.0;
            let (mut both, mut only_left, mut only_right) = (0, 0, 0);
            let mut gaps: Vec<f32> = Vec::new();
            let mut edges: [Vec<f32>; 4] = Default::default();
            let (mut figures, mut lengths) = ([0usize; 2], [0usize; 2]);
            let near = at.checked_sub(1).map_or(left, |i| valleys[i].from);
            let far = valleys.get(at + 1).map_or(right, |v| v.to);
            for (index, row) in rows.iter().enumerate() {
                if let Some(k) = row.pieces.iter().position(|p| p.0 < centre && p.1 > centre) {
                    crossed += 1;
                    early += usize::from(index < body);
                    lone += usize::from(row.pieces.len() == 1);
                    numeric += usize::from(kinds[index][k]);
                    places += share(index, count);
                    continue;
                }
                let before = (0..row.pieces.len())
                    .filter(|&k| row.pieces[k].1 <= centre)
                    .max_by(|&a, &b| row.pieces[a].1.total_cmp(&row.pieces[b].1));
                let after = (0..row.pieces.len())
                    .filter(|&k| row.pieces[k].0 >= centre)
                    .min_by(|&a, &b| row.pieces[a].0.total_cmp(&row.pieces[b].0));
                if let (Some(b), Some(a)) = (before, after) {
                    gaps.push(row.pieces[a].0 - row.pieces[b].1);
                }
                let before = before.filter(|&k| row.pieces[k].1 > near);
                let after = after.filter(|&k| row.pieces[k].0 < far);
                match (before.is_some(), after.is_some()) {
                    (true, true) => both += 1,
                    (true, false) => only_left += 1,
                    (false, true) => only_right += 1,
                    _ => {}
                }
                for (side, held) in [before, after].into_iter().enumerate() {
                    if let Some(k) = held {
                        let piece = &row.pieces[k];
                        edges[2 * side].push(piece.0);
                        edges[2 * side + 1].push(piece.1);
                        figures[side] += usize::from(kinds[index][k]);
                        lengths[side] += chars(&piece.2);
                    }
                }
            }
            let ink = edges[0].len().max(1) as f32;
            let blot = edges[2].len().max(1) as f32;
            let upright: f32 = ctx
                .page
                .rules
                .iter()
                .filter(|r| r.w <= 1.5 && r.cx() > valley.from - 1.0 && r.cx() < valley.to + 1.0)
                .map(|r| (r.bottom().min(bottom) - r.y.max(top)).max(0.0))
                .fold(0.0, f32::max)
                / (bottom - top).max(1.0);
            let flat: Vec<&Rect> = ctx
                .page
                .rules
                .iter()
                .filter(|r| {
                    r.h <= 1.5
                        && r.w >= size
                        && r.cy() > top - 0.5 * size
                        && r.cy() < bottom + 0.5 * size
                })
                .collect();
            let over = flat
                .iter()
                .filter(|r| r.x < centre && r.right() > centre)
                .count();
            let broken = flat
                .iter()
                .filter(|r| {
                    r.right() <= centre
                        && r.right() > near
                        && flat
                            .iter()
                            .any(|o| (o.cy() - r.cy()).abs() < 1.0 && o.x >= centre && o.x < far)
                })
                .count();
            let width = valley.to - valley.from;
            let mut sorted = gaps.clone();
            [
                share(valley.depth, count),
                valley.depth as f32,
                count as f32,
                width / size,
                share(valley.left.saturating_sub(valley.depth), count),
                share(valley.right.saturating_sub(valley.depth), count),
                share(early, crossed),
                (crossed - early) as f32,
                share(crossed - early, count - body.min(count)),
                share(lone, crossed),
                numeric as f32,
                places / crossed.max(1) as f32,
                both as f32,
                share(both, count),
                share(only_left, count),
                share(only_right, count),
                agreement(&edges[0], size),
                agreement(&edges[1], size),
                agreement(&edges[2], size),
                agreement(&edges[3], size),
                figures[0] as f32 / ink,
                figures[1] as f32 / blot,
                lengths[0] as f32 / ink,
                lengths[1] as f32 / blot,
                gaps.iter().copied().fold(FAR * size, f32::min) / size,
                quantile(&mut sorted, 0.5) / size,
                width / middle,
                (centre - left) / (right - left).max(1.0),
                upright,
                over as f32,
                broken as f32,
                valleys.len() as f32,
                (centre - near) / size,
                (far - centre) / size,
                (valley.depth - least) as f32,
                share(body, count),
            ]
        })
        .collect()
}

/// Whether the strips are the entries of a contents list: titles, then page
/// numbers that do not fall. Dotted leaders can join a title to its number.
pub(crate) fn listing(ctx: &Ctx, strips: &[Vec<Line>]) -> bool {
    let Some((last, rest)) = strips.split_last() else {
        return false;
    };
    let folio = |text: &str| -> Option<usize> {
        let text = text.trim();
        let letters = !text.is_empty() && text.chars().all(|c| "ivxlc".contains(c));
        text.parse().ok().or(letters.then_some(0))
    };
    let texts: Vec<String> = last.iter().map(|line| line.text(ctx)).collect();
    let led: Vec<&str> = texts
        .iter()
        .filter(|text| leader(text))
        .filter_map(|text| text.rsplit(['.', '…', '·']).next())
        .collect();
    let rising = |known: &[usize]| {
        known.len() >= 3
            && known.windows(2).filter(|w| w[0] > w[1]).count() * 10 <= known.len()
            && known.last() > known.first()
    };
    if led.len() * 2 >= texts.len() {
        let known: Vec<usize> = led.iter().filter_map(|text| folio(text)).collect();
        return known.len() * 10 >= led.len() * 9 && rising(&known);
    }
    let Some(first) = rest
        .iter()
        .max_by_key(|strip| strip.iter().map(|l| l.text(ctx).len()).sum::<usize>())
    else {
        return false;
    };
    let known: Vec<usize> = texts.iter().filter_map(|text| folio(text)).collect();
    let worded = first
        .iter()
        .filter(|line| line.text(ctx).chars().filter(|c| c.is_alphabetic()).count() >= 3)
        .count();
    known.len() * 10 >= texts.len() * 9 && worded * 10 >= first.len() * 7 && rising(&known)
}

/// The columns that a label from one place to another covers.
fn touched(from: f32, to: f32, slack: f32, tracks: &[(f32, f32)]) -> (usize, usize) {
    // Inset the ends to tolerate a label overhanging the next column.
    // A narrow track can be smaller than the inset. Give it credit
    // whenever the label covers the track's centre.
    let first = tracks
        .iter()
        .position(|&(a, b)| b >= from + slack || (a + b) / 2. >= from)
        .unwrap_or(0);
    let last = tracks
        .iter()
        .rposition(|&(a, b)| a <= to - slack || (a + b) / 2. <= to)
        .unwrap_or(first);
    (first.min(last), last.max(first))
}

fn own(piece: &Rect, size: f32, tracks: &[(f32, f32)]) -> (usize, usize) {
    touched(piece.x, piece.right(), inset(piece, size), tracks)
}

fn inset(piece: &Rect, size: f32) -> f32 {
    (0.25 * piece.w).min(size)
}

fn text_of(ctx: &Ctx, words: &[u32]) -> String {
    let texts: Vec<&str> = words.iter().map(|&id| ctx.word(id).text.as_str()).collect();
    texts.join(" ")
}

fn reach(
    ctx: &Ctx,
    piece: &Rect,
    size: f32,
    others: &[(f32, f32)],
    tracks: &[(f32, f32)],
) -> (usize, usize) {
    let (from, to) = (piece.x, piece.right());
    let slack = inset(piece, size);
    let touched = |from, to| touched(from, to, slack, tracks);
    let own = touched(from, to);
    let line = ctx
        .page
        .rules
        .iter()
        .filter(|r| {
            r.h <= 1.5
                && r.x <= from + size
                && r.right() >= to - size
                && r.cy() > piece.cy()
                && r.cy() - piece.bottom() < 1.2 * size
        })
        .min_by(|a, b| a.cy().total_cmp(&b.cy()));
    if let Some(line) = line {
        let shared = others
            .iter()
            .any(|o| (o.0 - from).abs() > 0.1 && o.0 < line.right() && o.1 > line.x);
        if !shared {
            let (first, last) = touched(line.x, line.right());
            return (first.min(own.0), last.max(own.1));
        }
    }
    let middle = (from + to) / 2.0;
    let mut best = own;
    for first in 1..=own.0 {
        for last in own.1..tracks.len() {
            let (left, right) = (tracks[first].0, tracks[last].1);
            let free = !others
                .iter()
                .any(|o| (o.0 - from).abs() > 0.1 && o.0 < right && o.1 > left);
            if free
                && last > first
                && last - first > best.1 - best.0
                && ((left + right) / 2.0 - middle).abs() < 0.8 * size
            {
                best = (first, last);
            }
        }
    }
    best
}

fn flag(value: bool) -> f32 {
    f32::from(u8::from(value))
}

fn share(part: usize, whole: usize) -> f32 {
    part as f32 / whole.max(1) as f32
}

fn year(ctx: &Ctx, words: &[u32]) -> bool {
    words.last().is_some_and(|&id| {
        let text = ctx.word(id).text.as_str();
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        digits.len() == 4
            && (digits.starts_with("19") || digits.starts_with("20"))
            && !text.contains([',', '.', '$', '%'])
    })
}

impl Plan {
    pub(crate) fn new(ctx: &Ctx, sheet: &Sheet, taken: &[usize], bbox: Rect) -> Option<Self> {
        Self::cut(ctx, sheet, taken, bbox, |_, _, traits| {
            super::super::judge::ditch(traits) > 0.5
        })
    }

    pub(crate) fn cut(
        ctx: &Ctx,
        sheet: &Sheet,
        taken: &[usize],
        bbox: Rect,
        mut real: impl FnMut(f32, f32, &Ditch) -> bool,
    ) -> Option<Self> {
        let mut lines: HashMap<u32, usize> = HashMap::new();
        let mut words: Vec<u32> = Vec::new();
        for &at in taken {
            let piece = &sheet.pieces[at];
            words.extend(&piece.words);
            lines.extend(piece.words.iter().map(|&id| (id, piece.line)));
        }
        let mut rows: BTreeMap<usize, Row> = BTreeMap::new();
        let mut sizes = Vec::new();
        for piece in pieces(ctx, &words) {
            sizes.push(piece.size);
            // A small reference mark behind an entry leaves the gap beside it as wide.
            let small = |id: &&u32| ctx.word(**id).size <= 0.85 * piece.size;
            let marks = piece.words.iter().rev().take_while(small).count();
            let ink = match piece.words.len() - marks {
                0 => piece.anchor,
                own => union_all(piece.words[..own].iter().map(|&id| ctx.word(id).bbox)),
            };
            rows.entry(lines[&piece.words[0]])
                .or_insert_with(|| Row { pieces: Vec::new() })
                .pieces
                .push((ink.x, ink.right(), piece));
        }
        let size = quantile(&mut sizes, 0.5).max(1.0);
        if rows.values().filter(|r| r.pieces.len() >= 2).count() < 2 {
            return None;
        }
        let all: Vec<&Row> = rows.values().collect();
        let valleys = valleys(&all, size);
        let gutters: Vec<(f32, f32)> = ditches(ctx, &all, &valleys, size)
            .iter()
            .zip(&valleys)
            .filter(|(traits, valley)| real(valley.from, valley.to, traits))
            .map(|(_, valley)| (valley.from, valley.to))
            .collect();
        if gutters.is_empty() {
            return None;
        }
        let mut tracks: Vec<(f32, f32)> = Vec::with_capacity(gutters.len() + 1);
        let mut left = bbox.x;
        for gutter in &gutters {
            tracks.push((left, gutter.0));
            left = gutter.1;
        }
        tracks.push((left, bbox.right()));
        let cuts: Vec<f32> = gutters.iter().map(|g| (g.0 + g.1) / 2.0).collect();
        let track = |x: f32| cuts.iter().filter(|cut| **cut < x).count();
        let mut courses: Vec<Course> = Vec::with_capacity(rows.len());
        for row in rows.into_values() {
            let parts: Vec<Part> = row
                .pieces
                .into_iter()
                .map(|(_, _, piece)| {
                    let slack = (0.25 * piece.anchor.w).min(piece.size);
                    let (from, to) = (
                        track(piece.anchor.x + slack),
                        track(piece.anchor.right() - slack),
                    );
                    Part {
                        bbox: union_all(piece.words.iter().map(|&id| ctx.word(id).bbox)),
                        from: from.min(to),
                        to,
                        figure: figure(ctx, &piece),
                        year: year(ctx, &piece.words),
                        words: piece.words,
                    }
                })
                .collect();
            let mut heights: Vec<f32> = parts
                .iter()
                .flat_map(|p| &p.words)
                .map(|&id| word_baseline(ctx.word(id)))
                .collect();
            courses.push(Course {
                bbox: union_all(parts.iter().map(|p| p.bbox)),
                baseline: quantile(&mut heights, 0.5),
                parts,
            });
        }
        let pitches: Vec<f32> = courses
            .windows(2)
            .map(|pair| pair[1].baseline - pair[0].baseline)
            .filter(|pitch| *pitch > 0.5 * size)
            .collect();
        Some(Self {
            pitch: quantile(&mut pitches.clone(), 0.1).max(0.5 * size),
            middle: quantile(&mut pitches.clone(), 0.5).max(0.5 * size),
            tracks,
            courses,
            bbox,
            size,
        })
    }

    fn describe(&self, ctx: &Ctx) -> Vec<[f32; DATA]> {
        let em = self.size;
        let left = self
            .courses
            .iter()
            .map(|c| c.bbox.x)
            .fold(f32::MAX, f32::min);
        let level: Vec<&Rect> = ctx
            .page
            .rules
            .iter()
            .filter(|r| r.h <= 1.5 && r.w >= em && r.overlap_x(&self.bbox) > 0.5 * r.w)
            .collect();
        let step = |at: usize| self.courses[at + 1].baseline - self.courses[at].baseline;
        let count = self.courses.len();
        self.courses
            .iter()
            .enumerate()
            .map(|(at, course)| {
                let (mut chars, mut bold, mut italic, mut letters, mut upper) = (0, 0, 0, 0, 0);
                let mut sizes = Vec::new();
                for &id in course.parts.iter().flat_map(|p| &p.words) {
                    let word = ctx.word(id);
                    let length = word.text.chars().count();
                    chars += length;
                    letters += word.text.chars().filter(|c| c.is_alphabetic()).count();
                    upper += word.text.chars().filter(|c| c.is_uppercase()).count();
                    if let Some(font) = ctx.font(id) {
                        bold += if font.bold { length } else { 0 };
                        italic += if font.italic { length } else { 0 };
                    }
                    sizes.push(word.size);
                }
                let first = course.parts.iter().find(|p| p.from == 0);
                let others = course.parts.iter().filter(|p| p.from > 0);
                let rest = others.clone().count();
                let opening = first.map_or("", |p| ctx.word(p.words[0]).text.as_str());
                let closing =
                    first.map_or("", |p| ctx.word(p.words[p.words.len() - 1]).text.as_str());
                let covered = |from: f32, to: f32| {
                    let spans = level
                        .iter()
                        .filter(|r| r.cy() > from && r.cy() <= to)
                        .map(|r| (r.x.max(self.bbox.x), r.right().min(self.bbox.right())))
                        .collect();
                    merge_intervals(spans, 0.0)
                        .iter()
                        .map(|s| s.1 - s.0)
                        .sum::<f32>()
                        / self.bbox.w.max(1.0)
                };
                let above = if at > 0 {
                    self.courses[at - 1].baseline
                } else {
                    course.bbox.y - em
                };
                let below = if at + 1 < count {
                    self.courses[at + 1].baseline - 0.5 * em
                } else {
                    course.bbox.bottom() + em
                };
                let middle = Rect::new(course.bbox.x, course.bbox.cy(), course.bbox.w, 0.1);
                let painted = ctx
                    .page
                    .fills
                    .iter()
                    .filter(|f| {
                        f.y < middle.y && f.bottom() > middle.y && f.h < 0.5 * self.bbox.h.max(em)
                    })
                    .map(|f| f.overlap_x(&course.bbox))
                    .fold(0.0, f32::max)
                    / course.bbox.w.max(1.0);
                let filled = course
                    .parts
                    .iter()
                    .map(|p| p.to - p.from + 1)
                    .sum::<usize>();
                [
                    share(filled, self.tracks.len()),
                    flag(first.is_some()),
                    share(others.clone().filter(|p| p.figure && !p.year).count(), rest),
                    share(others.clone().filter(|p| p.year).count(), rest),
                    share(bold, chars),
                    share(italic, chars),
                    share(upper, letters),
                    share(
                        course.parts.iter().filter(|p| p.to > p.from).count(),
                        course.parts.len(),
                    ),
                    flag(opening.starts_with(char::is_lowercase)),
                    flag(closing.ends_with(':')),
                    flag(
                        closing.ends_with([',', '-', '–', '—', '&', '/', '('])
                            || ["and", "of", "the", "to", "for", "in", "or", "by", "from"]
                                .contains(&closing),
                    ),
                    first.map_or(-1.0, |p| (p.bbox.x - left) / em),
                    first.map_or(0.0, |p| p.bbox.w / em),
                    covered(course.baseline - 0.1 * em, below),
                    covered(above + 0.1 * em, course.baseline - 0.5 * em),
                    painted.min(1.0),
                    quantile(&mut sizes, 0.5) / em,
                    course.parts.len() as f32,
                    rest as f32,
                    chars as f32 / 10.0,
                    if at > 0 {
                        (step(at - 1) / em).min(FAR)
                    } else {
                        FAR
                    },
                    if at + 1 < count {
                        (step(at) / em).min(FAR)
                    } else {
                        FAR
                    },
                    if at > 0 {
                        (step(at - 1) / self.pitch).min(FAR)
                    } else {
                        FAR
                    },
                    if at + 1 < count {
                        (step(at) / self.pitch).min(FAR)
                    } else {
                        FAR
                    },
                ]
            })
            .collect()
    }

    pub(crate) fn seams(&self, ctx: &Ctx) -> Vec<Seam> {
        let data = self.describe(ctx);
        let em = self.size;
        let count = self.courses.len();
        let mut edges = vec![f32::MIN; self.tracks.len()];
        for part in self.courses.iter().flat_map(|c| &c.parts) {
            if part.from == part.to {
                edges[part.to] = edges[part.to].max(part.bbox.right());
            }
        }
        let opened = share(data.iter().filter(|d| d[1] > 0.0).count(), count);
        let ruled = share(data.iter().filter(|d| d[13] > 0.5).count(), count);
        let mean = |at: usize| data.iter().map(|d| d[at]).sum::<f32>() / count.max(1) as f32;
        let (fill, amounts) = (mean(0), mean(2));
        (1..count)
            .map(|at| {
                let (above, below) = (&self.courses[at - 1], &self.courses[at]);
                let step = below.baseline - above.baseline;
                let mut rooms: Vec<f32> = Vec::new();
                let mut lead = FAR;
                let (mut shared, mut fresh, mut both) = (0, 0, 0);
                for part in &below.parts {
                    let Some(over) = above
                        .parts
                        .iter()
                        .find(|p| p.from <= part.to && p.to >= part.from)
                    else {
                        fresh += 1;
                        continue;
                    };
                    shared += 1;
                    both += usize::from(part.figure && over.figure);
                    let next = ctx.word(part.words[0]).bbox.w;
                    let room = ((edges[over.to.min(edges.len() - 1)] - over.bbox.right() - next)
                        / em)
                        .clamp(-FAR, FAR);
                    if part.from == 0 {
                        lead = room;
                    }
                    rooms.push(room);
                }
                let gone = above
                    .parts
                    .iter()
                    .filter(|p| !below.parts.iter().any(|q| q.from <= p.to && q.to >= p.from))
                    .count();
                let mut traits = Vec::with_capacity(SEAM);
                traits.extend(data[at - 1]);
                traits.extend(data[at]);
                traits.extend(data.get(at + 1).copied().unwrap_or([-1.0; DATA]));
                traits.extend([
                    step / em,
                    step / self.pitch,
                    step / self.middle,
                    self.middle / self.pitch,
                    shared as f32,
                    fresh as f32,
                    gone as f32,
                    both as f32,
                    rooms.iter().copied().fold(FAR, f32::min),
                    rooms.iter().copied().fold(-FAR, f32::max),
                    lead,
                    data[at][11] - data[at - 1][11],
                    data[at][4] - data[at - 1][4],
                    data[at][16] - data[at - 1][16],
                    (below.bbox.y - above.bbox.bottom()) / em,
                    at as f32,
                    (count - at) as f32,
                    self.tracks.len() as f32,
                    opened,
                    ruled,
                    fill,
                    amounts,
                    flag(above.parts.iter().all(|p| p.to == 0)),
                    flag(below.parts.iter().all(|p| p.to == 0)),
                    if at > 1 {
                        step / (above.baseline - self.courses[at - 2].baseline).max(0.1 * em)
                    } else {
                        0.0
                    },
                    if at + 1 < count {
                        step / (self.courses[at + 1].baseline - below.baseline).max(0.1 * em)
                    } else {
                        0.0
                    },
                ]);
                traits.try_into().expect("every seam trait is measured")
            })
            .collect()
    }

    pub(crate) fn crowns(&self, ctx: &Ctx) -> Vec<Crown> {
        let data = self.describe(ctx);
        let count = self.courses.len();
        let amounts = data.iter().position(|d| d[2] >= 0.5);
        let figures = data.iter().position(|d| d[2] > 0.0);
        let full = data.iter().position(|d| d[0] >= 0.7);
        let mean = |from: usize, at: usize| {
            let rest = &data[from.min(count - 1)..];
            rest.iter().map(|d| d[at]).sum::<f32>() / rest.len() as f32
        };
        let away = |place: Option<usize>, at: usize| {
            place.map_or(FAR, |p| (p as f32 - at as f32).clamp(-FAR, FAR))
        };
        (0..count)
            .map(|at| {
                let mut traits = Vec::with_capacity(CROWN);
                for other in [
                    at as isize - 1,
                    at as isize,
                    at as isize + 1,
                    at as isize + 2,
                ] {
                    traits.extend(
                        usize::try_from(other)
                            .ok()
                            .and_then(|other| data.get(other).copied())
                            .unwrap_or([-1.0; DATA]),
                    );
                }
                let after = at + 1;
                traits.extend([
                    at as f32,
                    (count - at) as f32,
                    self.tracks.len() as f32,
                    away(amounts, at),
                    away(figures, at),
                    away(full, at),
                    mean(after, 0),
                    mean(after, 1),
                    mean(after, 2),
                    mean(after, 4),
                    data[at][4] - mean(after, 4),
                    self.middle / self.pitch,
                ]);
                traits.try_into().expect("every crown trait is measured")
            })
            .collect()
    }
}

fn depth(crowns: &[f32]) -> usize {
    let sure = |p: f32| p.clamp(0.001, 0.999).ln();
    let mut score: f32 = crowns.iter().map(|p| sure(1.0 - p)).sum();
    let mut best = (score, 0);
    for (at, p) in crowns.iter().enumerate() {
        score += sure(*p) - sure(1.0 - p);
        if score > best.0 {
            best = (score, at + 1);
        }
    }
    best.1
}

fn fits(row: &[(usize, usize)], course: &Course) -> bool {
    course.parts.iter().all(|p| {
        row.iter()
            .all(|r| (p.from, p.to) == *r || p.to < r.0 || p.from > r.1)
    })
}

type Label = (usize, usize, String);

impl Course {
    /// The entries of the line: its columns, its place, and whether it is a
    /// number. Words set wide apart are parts of one entry in their column.
    fn entries(&self, ctx: &Ctx) -> Vec<(usize, usize, Rect, bool)> {
        let mut entries: Vec<(usize, usize, Rect, bool)> = Vec::new();
        for part in &self.parts {
            match entries
                .iter_mut()
                .find(|e| (e.0, e.1) == (part.from, part.to))
            {
                Some(entry) => {
                    entry.2 = entry.2.union(&part.bbox);
                    entry.3 &= part.figure;
                }
                None => entries.push((part.from, part.to, part.bbox, part.figure)),
            }
        }
        // A range, or an amount with its share in brackets, is a number too.
        for entry in entries.iter_mut().filter(|e| !e.3) {
            let own = |p: &&Part| (p.from, p.to) == (entry.0, entry.1);
            let mut parts = self.parts.iter().filter(own);
            let bare = |p: &Part| !text_of(ctx, &p.words).contains(char::is_alphabetic);
            entry.3 = parts.clone().any(|p| p.figure) && parts.all(bare);
        }
        entries
    }

    fn labels(&self, ctx: &Ctx) -> Vec<Label> {
        self.parts
            .iter()
            .map(|p| {
                let text: String = p
                    .words
                    .iter()
                    .map(|&id| ctx.word(id).text.as_str())
                    .collect();
                (p.from, p.to, text)
            })
            .collect()
    }
}

/// Whether a line holds amounts and is no part of a heading. Other columns can
/// hold words when the line has a label or a second amount.
fn counted(ctx: &Ctx, line: &Course) -> bool {
    let labelled = line.parts.iter().any(|p| p.from == 0);
    let beside = line.parts.iter().filter(|p| p.from > 0);
    let entries: Vec<String> = beside.map(|p| text_of(ctx, &p.words)).collect();
    let word = |part: &str| part.chars().nth(1).is_some();
    let named = |text: &&String| text.split(|c: char| !c.is_alphabetic()).any(word);
    let (words, others): (Vec<&String>, Vec<&String>) = entries.iter().partition(named);
    let amounts = others.iter().filter(|text| amount(text)).count();
    amounts > 0 && (labelled || words.is_empty() || amounts > 1)
}

/// "$ 4,466", "2,010" and "€12.5", but not "2012", "1.2" or "$000".
fn amount(text: &str) -> bool {
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    let bare = text.trim_matches(|c: char| !c.is_ascii_digit());
    let whole = bare.split('.').next().unwrap_or_default();
    let mut groups = whole.split(',');
    let first = groups.next().is_some_and(|g| g.len() <= 3 && digits(g));
    let rest: Vec<&str> = groups.collect();
    let grouped = first && !rest.is_empty() && rest.iter().all(|g| g.len() == 3 && digits(g));
    grouped || text.contains(['$', '€', '£', '¥']) && text.contains(|c| ('1'..='9').contains(&c))
}

fn worded(text: &str) -> bool {
    text.chars().any(char::is_alphabetic)
}

impl Plan {
    fn head(&self, ctx: &Ctx) -> usize {
        let crowns: Vec<f32> = self
            .crowns(ctx)
            .iter()
            .map(super::super::judge::crown)
            .collect();
        let head = depth(&crowns);
        let mut lines = self.courses[..head].iter();
        let Some(mut body) = lines.position(|line| counted(ctx, line)) else {
            return head;
        };
        // The lines of an entry centred beside the amounts stand closer than
        // two rows can.
        while body > 0
            && self.courses[body].baseline - self.courses[body - 1].baseline < 0.9 * self.size
        {
            body -= 1;
        }
        body
    }

    fn stacked(self, ctx: &Ctx) -> Vec<Self> {
        let head = self.head(ctx);
        let labels: Vec<Vec<Label>> = self.courses.iter().map(|c| c.labels(ctx)).collect();
        let starts = (0..head)
            .filter(|&h| labels[h].len() >= 2 && labels[h].iter().any(|l| worded(&l.2)))
            .map(|h| {
                (head + h + 1..labels.len())
                    .filter(|&r| {
                        labels[r] == labels[h]
                            && self.courses[r - h..r]
                                .iter()
                                .all(|c| !c.parts.iter().any(|p| p.figure && !p.year))
                    })
                    .map(|r| r - h)
                    .collect::<Vec<usize>>()
            })
            .find(|starts| !starts.is_empty())
            .unwrap_or_default();
        if starts.is_empty() {
            return vec![self];
        }
        let mut parts = Vec::with_capacity(starts.len() + 1);
        let mut rest = self.courses;
        for start in starts.into_iter().rev() {
            parts.push(rest.split_off(start));
        }
        parts.push(rest);
        parts
            .into_iter()
            .rev()
            .map(|courses| Self {
                bbox: union_all(courses.iter().map(|c| c.bbox)),
                tracks: self.tracks.clone(),
                courses,
                ..self
            })
            .collect()
    }

    fn abreast(self, ctx: &Ctx) -> Vec<Self> {
        let cols = self.tracks.len();
        let head = self.head(ctx);
        let width = self.courses[..head.min(self.courses.len())]
            .iter()
            .filter(|c| c.parts.len() == cols)
            .find_map(|course| {
                let labels = course.labels(ctx);
                (2..=cols / 2)
                    .filter(|width| cols.is_multiple_of(*width))
                    .find(|&width| {
                        worded(&labels[0].2)
                            && (width..cols).all(|at| labels[at].2 == labels[at - width].2)
                    })
            });
        let Some(width) = width else {
            return vec![self];
        };
        if self
            .courses
            .iter()
            .flat_map(|c| &c.parts)
            .any(|p| p.from / width != p.to / width)
        {
            return vec![self];
        }
        let mut sides: Vec<Self> = self
            .tracks
            .chunks(width)
            .map(|tracks| Self {
                tracks: tracks.to_vec(),
                courses: Vec::new(),
                bbox: self.bbox,
                ..self
            })
            .collect();
        for course in self.courses {
            let mut shares: Vec<Vec<Part>> = sides.iter().map(|_| Vec::new()).collect();
            for mut part in course.parts {
                let side = part.from / width;
                part.from -= side * width;
                part.to -= side * width;
                shares[side].push(part);
            }
            for (side, parts) in sides.iter_mut().zip(shares) {
                if !parts.is_empty() {
                    side.courses.push(Course {
                        bbox: union_all(parts.iter().map(|p| p.bbox)),
                        baseline: course.baseline,
                        parts,
                    });
                }
            }
        }
        for side in &mut sides {
            side.bbox = union_all(side.courses.iter().map(|c| c.bbox));
        }
        sides
    }

    fn build(self, ctx: &Ctx, likely: f32) -> Vec<TableNode> {
        let words: usize = self.words();
        let tables: Vec<TableNode> = self
            .abreast(ctx)
            .into_iter()
            .flat_map(|side| side.stacked(ctx))
            .filter_map(|plan| assemble(ctx, plan, likely))
            .collect();
        if tables.iter().map(|t| t.words().count()).sum::<usize>() == words {
            tables
        } else {
            Vec::new()
        }
    }

    fn words(&self) -> usize {
        self.courses
            .iter()
            .flat_map(|c| &c.parts)
            .map(|p| p.words.len())
            .sum()
    }
}

/// A gutter between two sets of row rules separates the tables even when
/// the rows line up and the field detector has gathered them together.
pub(in crate::layout) fn parallel(
    ctx: &Ctx,
    sheet: &Sheet,
    field: &Field,
    grids: &[super::Grid],
    available: &[bool],
) -> Option<Vec<TableNode>> {
    if grids.len() < 2 {
        return None;
    }
    let mut panels: Vec<_> = grids
        .iter()
        .filter(|g| {
            g.rows >= 3
                && !g.ambiguous
                && g.bbox.w <= 0.65 * field.bbox.w
                && g.bbox.intersection_area(&field.bbox) >= 0.65 * g.bbox.area()
        })
        .collect();
    if !(2..=8).contains(&panels.len()) {
        return None;
    }
    panels.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
    if panels.windows(2).any(|p| {
        p[0].bbox.right() + 1. > p[1].bbox.x
            || p[0].rows != p[1].rows
            || p[0]
                .row_edges
                .iter()
                .zip(&p[1].row_edges)
                .any(|(a, b)| (a - b).abs() > 2.)
    }) {
        return None;
    }
    // No part of the body may fall in the gutter between panels.
    if field.pieces.iter().any(|&i| {
        let piece = sheet.pieces[i].bbox;
        let first = panels[0].bbox;
        piece.cy() >= first.y
            && piece.cy() <= first.bottom()
            && !panels.iter().any(|g| g.bbox.contains_center(&piece))
    }) {
        return None;
    }
    let mut tables = vec![];
    for panel in panels {
        let bbox = panel.bbox;
        let indices: Vec<_> = field
            .pieces
            .iter()
            .copied()
            .filter(|&i| {
                let p = sheet.pieces[i].bbox;
                bbox.contains_center(&p)
                    || (panel.rows_only
                        && p.cx() >= bbox.x
                        && p.cx() <= bbox.right()
                        && p.cy() < bbox.y
                        && p.cy() > bbox.y - 4. * ctx.stats.body)
            })
            .collect();
        if indices.len() < 4 {
            return None;
        }
        let region = union_all(indices.iter().map(|&i| sheet.pieces[i].bbox));
        let plan = Plan::new(ctx, sheet, &indices, region)?;
        let table = assemble_bands(ctx, plan, field.likely, Some(panel))?;
        let words: usize = indices.iter().map(|&i| sheet.pieces[i].words.len()).sum();
        if table.rows < 3
            || table.cols < 2
            || table.words().count() != words
            || table.words().any(|i| !available[i as usize])
        {
            return None;
        }
        tables.push(table);
    }
    // Allow an external heading and footnotes to return to the text flow.
    // Refuse a split that would strand the main body of the field.
    if tables.iter().map(|t| t.words().count()).sum::<usize>() * 5 < field.words * 4
        || tables.windows(2).any(|p| p[0].rows != p[1].rows)
    {
        return None;
    }
    Some(tables)
}

// A second set of period labels can be isolated inside a field that
// spans two statements. Recompute both column layouts independently.
// A failed split leaves the original reading intact.
pub(crate) fn statements(
    ctx: &Ctx,
    sheet: &Sheet,
    field: &Field,
    fields: &[Field],
    available: &[bool],
) -> Vec<TableNode> {
    let parts = &field.pieces;
    let line = |i: usize| sheet.pieces[i].line;
    let Some(&start) = parts.first() else {
        return Vec::new();
    };
    let first = line(start);
    let top = &parts[..parts.partition_point(|&i| line(i) == first)];
    let label = |i: usize| {
        let words = &sheet.pieces[i].words;
        (words.len() == 1 && year(ctx, words)).then(|| ctx.word(words[0]).text.as_str())
    };
    if top.len() >= 2 && top.iter().all(|&i| label(i).is_some()) {
        for other in fields {
            let h = &other.pieces;
            let Some(&start) = h.first() else {
                continue;
            };
            let row = line(start);
            if h.len() < 2
                || h.len() > top.len()
                || row <= first + 2
                || line(h[h.len() - 1]) != row
                || !field.bbox.contains_center(&other.bbox)
                || !h.iter().zip(top).all(|(&a, &b)| label(a) == label(b))
            {
                continue;
            }
            let (a, b) = parts.split_at(parts.partition_point(|&i| line(i) < row));
            if b.first().is_none_or(|&i| line(i) <= row) {
                continue;
            }
            let read = |indices: &[usize]| {
                let bbox = union_all(indices.iter().map(|&i| sheet.pieces[i].bbox));
                Plan::new(ctx, sheet, indices, bbox)?
                    .build(ctx, field.likely)
                    .into_iter()
                    .next()
            };
            let mut tail = h.clone();
            tail.extend_from_slice(b);
            if let (Some(upper), Some(lower)) = (read(a), read(&tail))
                && upper.rows >= 3
                && lower.rows >= 3
                && upper.cols as usize == top.len() + 1
                && lower.cols as usize == h.len() + 1
                && upper.words().count() + lower.words().count() == field.words + other.words
                && upper
                    .words()
                    .chain(lower.words())
                    .all(|i| available[i as usize])
            {
                return vec![upper, lower];
            }
        }
    }
    from_field(ctx, sheet, field)
}

pub(crate) fn from_field(ctx: &Ctx, sheet: &Sheet, field: &Field) -> Vec<TableNode> {
    let Some(plan) = Plan::new(ctx, sheet, &field.pieces, field.bbox) else {
        return Vec::new();
    };
    let cols = plan.tracks.len();
    if cols <= 3 {
        let mut strips: Vec<Vec<Line>> = (0..cols).map(|_| Vec::new()).collect();
        for part in plan.courses.iter().flat_map(|c| &c.parts) {
            strips[part.from].push(Line::build(ctx, part.words.clone()));
        }
        if listing(ctx, &strips) {
            return Vec::new();
        }
    }
    plan.build(ctx, field.likely)
}

pub(crate) fn rebuilt(ctx: &Ctx, table: &TableNode) -> Vec<TableNode> {
    let mut inside = vec![false; ctx.page.words.len()];
    for id in table.words() {
        inside[id as usize] = true;
    }
    let sheet = Sheet::cut(ctx, &inside);
    let all: Vec<usize> = (0..sheet.pieces.len()).collect();
    let bbox = union_all(sheet.pieces.iter().map(|p| p.bbox));
    Plan::new(ctx, &sheet, &all, bbox)
        .map(|plan| plan.build(ctx, table.confidence))
        .unwrap_or_default()
}

// The last row of a statement can be just two totals. A printed rule
// between them and an amount above is stronger than the wrapping score.
fn ruled_amounts(ctx: &Ctx, above: &Course, below: &Course) -> bool {
    if below.parts.len() < 2
        || below.parts.iter().any(|p| !p.figure || p.from != p.to)
        || !above
            .parts
            .iter()
            .any(|p| p.figure && p.from == p.to && below.parts.iter().any(|q| q.from == p.from))
    {
        return false;
    }
    ctx.page.rules.iter().any(|line| {
        line.h <= 1.5
            && line.cy() > above.bbox.cy()
            && line.cy() < below.bbox.cy()
            && line.x <= below.bbox.x
            && line.right() >= below.bbox.right()
    })
}

// A margin label can line up with the column headings. Keep it in the
// ordinary text flow when a page divider runs well past both ends of the
// table and the table's own rules end on the other side of that divider.
pub(crate) fn exclude_margin(ctx: &Ctx, table: &mut TableNode) {
    if table.cols < 3 || table.rows < 4 || table.ruled || table.modelled {
        return;
    }
    for col in [0, table.cols - 1] {
        if table.cells.iter().any(|c| {
            c.col <= col
                && c.col + c.colspan > col
                && (c.colspan != 1 || (!c.header && !c.words.is_empty()))
        }) {
            continue;
        }
        let mut labels = table
            .cells
            .iter()
            .filter(|c| c.col == col && !c.words.is_empty());
        let Some(label) = labels.next() else { continue };
        if labels.next().is_some() {
            continue;
        }
        let em = ctx.word(label.words[0]).size.max(1.);
        let body = union_all(
            table
                .cells
                .iter()
                .filter(|c| c.col != col)
                .flat_map(|c| c.words.iter())
                .map(|id| ctx.word(*id).bbox),
        );
        let note = union_all(label.words.iter().map(|id| ctx.word(*id).bbox));
        let (left, right) = if col == 0 {
            (note.right(), body.x)
        } else {
            (body.right(), note.x)
        };
        let Some(divider) = ctx.page.rules.iter().find(|r| {
            r.w <= 1.5
                && r.x > left
                && r.right() < right
                && r.y < body.y - 2. * em
                && r.bottom() > body.bottom() + 2. * em
        }) else {
            continue;
        };
        let across = |r: &Rect| {
            r.h <= 1.5
                && r.overlap_x(&body) >= 0.8 * body.w
                && if col == 0 {
                    r.x >= divider.right()
                } else {
                    r.right() <= divider.x
                }
        };
        if !ctx
            .page
            .rules
            .iter()
            .any(|r| across(r) && (r.y - body.y).abs() <= 2. * em)
            || !ctx
                .page
                .rules
                .iter()
                .any(|r| across(r) && (r.y - body.bottom()).abs() <= 2. * em)
        {
            continue;
        }
        table.cells.retain(|c| c.col != col);
        if col == 0 {
            for c in &mut table.cells {
                c.col -= 1;
            }
        }
        table.cols -= 1;
        table.bbox = body;
        break;
    }
}

// In a two-column schedule the right heading may wrap upwards above
// the left one. A thin line below both labels and a shared right edge
// keep that stack in its own column even when it overhangs the digits.
fn stacked_heading(ctx: &Ctx, plan: &Plan) -> Option<usize> {
    if plan.tracks.len() != 2 {
        return None;
    }
    let at = plan.courses.iter().position(|c| c.parts.len() > 1)?;
    if !(1..=5).contains(&at) {
        return None;
    }
    let leaf = &plan.courses[at];
    let [left, right] = leaf.parts.as_slice() else {
        return None;
    };
    let body = plan.courses.get(at + 1)?;
    let em = plan.size;
    let rule = ctx.page.rules.iter().any(|r| {
        r.h <= 1.5
            && r.x <= left.bbox.cx()
            && r.right() >= right.bbox.cx()
            && r.cy() > leaf.bbox.cy()
            && r.cy() < body.bbox.cy()
    });
    if !rule
        || left.bbox.right() + em >= right.bbox.x
        || plan.courses[..at].iter().any(|c| {
            c.parts.len() != 1
                || c.bbox.x <= left.bbox.right()
                || (c.bbox.right() - right.bbox.right()).abs() > em
        })
    {
        return None;
    }
    let mut heading = plan.courses[..=at]
        .iter()
        .flat_map(|c| &c.parts)
        .flat_map(|p| &p.words);
    (heading.all(|&id| ctx.font(id).is_some_and(|f| f.bold))
        && body
            .parts
            .iter()
            .flat_map(|p| &p.words)
            .any(|&id| ctx.font(id).is_some_and(|f| !f.bold)))
    .then_some(at + 1)
}

/// A label in the first column and one amount in the last: a row of its own
/// below another such line, and never the rest of a wrapped entry.
fn priced(ctx: &Ctx, course: &Course, cols: usize) -> bool {
    let [label, .., amount] = course.parts.as_slice() else {
        return false;
    };
    label.from == 0
        && amount.to + 1 == cols
        && lettered(ctx, &label.words)
        && sum(ctx, &amount.words)
}

/// Whether a label on a line of its own is the title of the rows below it and
/// not the first line of the label of the next row. It ends with a colon, or
/// the first word of the next label would have fitted beside it with room to
/// spare: labels reach as far as `edge`.
fn titled(ctx: &Ctx, course: &Course, next: &Course, edge: f32, size: f32) -> bool {
    let ([title], [label, _, ..]) = (course.parts.as_slice(), next.parts.as_slice()) else {
        return false;
    };
    let Some(&first) = label.words.first() else {
        return false;
    };
    let room = edge - title.bbox.right() - ctx.word(first).bbox.w;
    let fitted = room > 8.0 * size && label.bbox.x > title.bbox.x - 0.4 * size;
    title.from == 0
        && label.from == 0
        && (fitted || text_of(ctx, &title.words).trim_end().ends_with(':'))
        && text_of(ctx, &label.words).starts_with(char::is_uppercase)
}

/// Whether a line without a label and without amounts goes on with the entries
/// above it: each stands under one, no line is drawn between, and the text
/// begins with a small letter or a digit or is set closer than the rows.
fn continued(ctx: &Ctx, above: &Course, line: &Course, step: Option<f32>, size: f32) -> bool {
    let over = above.entries(ctx);
    let under = |entry: &(usize, usize, Rect, bool)| {
        !entry.3
            && entry.0 > 0
            && over
                .iter()
                .any(|e| (e.0, e.1) == (entry.0, entry.1) && entry.2.x > e.2.x - 0.4 * size)
    };
    let mut drawn = ctx.page.rules.iter().chain(&ctx.page.fills);
    let parted = drawn.any(|r| {
        let between = r.h <= 2.5 && r.cy() > above.baseline && r.cy() < line.bbox.cy();
        between
            && r.overlap_x(&line.bbox) > 0.0
            && !over
                .iter()
                .any(|entry| refine::underline_of(ctx, r, &entry.2, size))
    });
    let text = line.parts.first().map(|p| text_of(ctx, &p.words));
    let begins = |c: char| c.is_lowercase() || c.is_ascii_digit();
    line.entries(ctx).iter().all(under)
        && !parted
        && (text.is_some_and(|text| text.starts_with(begins))
            || step.is_some_and(|step| line.baseline - above.baseline < 0.9 * step))
}

/// A number that goes on in the next line, as "3.00–" does above "9.50%".
fn unfinished(text: &str) -> bool {
    text.contains(|c: char| c.is_ascii_digit())
        && text.ends_with(['-', '–', '—', '−', ',', ';', '/', '&'])
}

fn assemble(ctx: &Ctx, plan: Plan, likely: f32) -> Option<TableNode> {
    assemble_bands(ctx, plan, likely, None)
}

fn assemble_bands(
    ctx: &Ctx,
    mut plan: Plan,
    likely: f32,
    grid: Option<&super::Grid>,
) -> Option<TableNode> {
    let cols = plan.tracks.len();
    let seams: Vec<f32> = plan
        .seams(ctx)
        .iter()
        .map(super::super::judge::seam)
        .collect();
    let head = plan.head(ctx);
    // Parallel grids with a blank corner can lose the first named
    // record to the heading. Require two complete numeric rows below
    // the printed column names, one text line per physical band.
    let first_body = grid.is_some_and(|g| !g.rows_only && plan.courses.len() == g.rows as usize)
        && plan.courses.len() >= 3
        && plan.courses[0].parts.len() + 1 == cols
        && plan.courses[0]
            .parts
            .iter()
            .all(|p| p.from > 0 && !p.figure)
        && plan.courses[1..3].iter().all(|row| {
            row.parts.len() == cols
                && row.parts[0].from == 0
                && row.parts[1..].iter().filter(|p| p.figure).count() * 2 >= cols - 1
        });
    let head = if head == plan.courses.len() || first_body {
        1
    } else {
        head
    };
    let stacked = grid
        .is_none()
        .then(|| stacked_heading(ctx, &plan))
        .flatten();
    let head = stacked.unwrap_or(head);
    let mut goes_on = vec![false; plan.courses.len()];
    let mut below: Vec<headings::Label> = Vec::new();
    for at in (0..head).rev() {
        if stacked.is_some() {
            let course = &mut plan.courses[at];
            let start = 2 - course.parts.len();
            for (i, part) in course.parts.iter_mut().enumerate() {
                (part.from, part.to) = (start + i, start + i);
            }
            goes_on[at] = at + 1 < head;
            continue;
        }
        let course = &plan.courses[at];
        // Labels set beside each other at slightly different heights.
        let close =
            |other: &Course| (other.baseline - course.baseline).abs() < headings::CLOSE * plan.size;
        let inks: Vec<(f32, f32)> = plan.courses[..head]
            .iter()
            .filter(|c| close(c))
            .flat_map(|c| &c.parts)
            .map(|p| (p.bbox.x, p.bbox.right()))
            .collect();
        let mut line: Vec<headings::Label> = Vec::with_capacity(course.parts.len());
        for part in &course.parts {
            line.push(headings::Label {
                ink: part.bbox,
                span: own(&part.bbox, plan.size, &plan.tracks),
                text: text_of(ctx, &part.words),
            });
        }
        let names = match plan.courses.get(at + 1).filter(|_| at + 1 < head) {
            Some(next) => {
                let drawn = ctx.page.rules.iter().chain(&ctx.page.fills);
                let lines: Vec<&Rect> = drawn
                    .filter(|r| r.h <= 2.5 && r.cy() > course.bbox.y && r.cy() < next.bbox.cy())
                    .collect();
                let parted = |ink: &Rect| {
                    let mut below = lines.iter().filter(|r| r.cy() > ink.cy());
                    below.any(|r| r.overlap_x(ink) > 0.0)
                };
                let after: Vec<headings::Label> = next
                    .parts
                    .iter()
                    .map(|p| headings::Label {
                        ink: p.bbox,
                        span: (p.from, p.to),
                        text: String::new(),
                    })
                    .collect();
                let step = next.baseline - course.baseline;
                headings::named(&line, &after, &below, step, plan.size, parted)
            }
            None => vec![Names::Open; line.len()],
        };
        let level = plan.courses[at + 1..head].first().is_some_and(close);
        goes_on[at] = level || headings::goes_on(&names);
        let wide: Vec<(usize, usize)> = line
            .iter()
            .map(|label| reach(ctx, &label.ink, plan.size, &inks, &plan.tracks))
            .collect();
        let mut spans: Vec<(usize, usize)> = (line.iter().zip(&names).zip(&wide))
            .map(|((label, name), wide)| match *name {
                Names::On(span) if goes_on[at] => span,
                Names::Nothing if goes_on[at] => label.span,
                Names::All(span) if wide.0 > span.0 || wide.1 < span.1 => span,
                _ => *wide,
            })
            .collect();
        let named: Vec<Option<(usize, usize)>> = names
            .iter()
            .map(|name| match name {
                Names::All(span) => Some(*span),
                _ => None,
            })
            .collect();
        headings::apart(&mut spans, &named, &wide);
        for (label, span) in line.iter_mut().zip(&spans) {
            label.span = *span;
        }
        for (part, span) in plan.courses[at].parts.iter_mut().zip(&spans) {
            (part.from, part.to) = *span;
        }
        if at + 1 < head && (goes_on[at] || seams[at] > 0.5) && fits(&spans, &plan.courses[at + 1])
        {
            for label in line {
                match below.iter_mut().find(|b| b.span == label.span) {
                    Some(held) => {
                        held.ink = held.ink.union(&label.ink);
                        held.text = format!("{} {}", label.text, held.text);
                    }
                    None => below.push(label),
                }
            }
        } else {
            below = line;
        }
        // A file can hold the words of a line in another order.
        below.sort_by(|a, b| a.ink.x.total_cmp(&b.ink.x));
    }
    let mut rows: Vec<Vec<(usize, usize, Vec<u32>)>> = Vec::new();
    let mut heading = 0;
    let labels = plan.courses[head..].iter().flat_map(|c| &c.parts);
    let edge = labels
        .filter(|p| p.from == 0)
        .map(|p| p.bbox.right())
        .fold(f32::MIN, f32::max);
    // The usual step to a line that begins a row: one with a label and an amount.
    let mut steps: Vec<f32> = plan.courses[head..]
        .windows(2)
        .filter(|pair| pair[1].parts.iter().any(|p| p.from == 0))
        .filter(|pair| pair[1].parts.iter().any(|p| p.from > 0 && p.figure))
        .map(|pair| pair[1].baseline - pair[0].baseline)
        .collect();
    let step = (!steps.is_empty()).then(|| median(&mut steps));
    // The columns in which the row holds a whole number, or a dash, already.
    let mut taken: Vec<usize> = Vec::new();
    for (at, course) in plan.courses.iter().enumerate() {
        let entries = course.entries(ctx);
        let number = |p: &&Part| entries.iter().any(|e| (e.0, e.1) == (p.from, p.to) && e.3);
        let numbers: Vec<&Part> = course
            .parts
            .iter()
            .filter(|p| p.from == p.to && p.from > 0)
            .filter(number)
            .collect();
        let joined = at > 0
            && at != head
            && (seams[at - 1] > 0.5
                || goes_on[at - 1]
                || at > head && continued(ctx, &plan.courses[at - 1], course, step, plan.size))
            && !ruled_amounts(ctx, &plan.courses[at - 1], course)
            && !(priced(ctx, &plan.courses[at - 1], cols) && priced(ctx, course, cols))
            && (at < head || !numbers.iter().any(|p| taken.contains(&p.from)))
            && !(at > head && titled(ctx, &plan.courses[at - 1], course, edge, plan.size))
            && !grid.is_some_and(|g| {
                g.row_edges
                    .iter()
                    .any(|y| *y > plan.courses[at - 1].bbox.cy() && *y < course.bbox.cy())
            })
            && rows.last().is_some_and(|row| {
                let spans: Vec<(usize, usize)> = row.iter().map(|c| (c.0, c.1)).collect();
                fits(&spans, course)
            });
        if !joined {
            rows.push(Vec::new());
            taken.clear();
        }
        let whole = |p: &&&Part| !unfinished(&text_of(ctx, &p.words));
        taken.extend(numbers.iter().filter(whole).map(|p| p.from));
        let row = rows.last_mut()?;
        for part in &course.parts {
            match row.iter_mut().find(|c| c.0 <= part.to && c.1 >= part.from) {
                Some(cell) => {
                    cell.0 = cell.0.min(part.from);
                    cell.1 = cell.1.max(part.to);
                    cell.2.extend(&part.words);
                }
                None => row.push((part.from, part.to, part.words.clone())),
            }
        }
        if at < head {
            heading = rows.len();
        }
    }
    if rows.len() < 2 {
        return None;
    }
    let mut cells = Vec::with_capacity(rows.len() * cols);
    for (row, held) in rows.iter_mut().enumerate() {
        held.sort_by_key(|c| c.0);
        let mut col = 0;
        let mut add = |col: usize, span: usize, words: Vec<u32>| {
            cells.push(TableCell {
                row: row as u32,
                col: col as u32,
                rowspan: 1,
                colspan: span as u32,
                header: row < heading,
                rect: if words.is_empty() {
                    Rect::default()
                } else {
                    union_all(words.iter().map(|&id| ctx.word(id).bbox))
                },
                words,
            });
        };
        let single = |(from, to, words): (usize, usize, Vec<u32>)| {
            if from == to {
                return vec![(from, to, words)];
            }
            parted(ctx, from, to, &words, &plan.tracks, plan.size)
        };
        for (from, to, words) in held.drain(..).flat_map(single) {
            while col < from {
                add(col, 1, Vec::new());
                col += 1;
            }
            add(from, to - from + 1, words);
            col = to + 1;
        }
        while col < cols {
            add(col, 1, Vec::new());
            col += 1;
        }
    }
    let mut table = TableNode {
        bbox: plan.bbox,
        rows: rows.len() as u32,
        cols: cols as u32,
        cells,
        ruled: false,
        modelled: false,
        confidence: likely.clamp(0.3, 0.9),
    };
    drop_empty_tracks(&mut table);
    merge_stub(&mut table);
    Some(table)
}

/// An entry that covers several columns has no wide gap where two of them meet.
/// Words with such a gap between them are entries of their own.
fn parted(
    ctx: &Ctx,
    from: usize,
    to: usize,
    words: &[u32],
    tracks: &[(f32, f32)],
    size: f32,
) -> Vec<(usize, usize, Vec<u32>)> {
    let lines = lines_from(ctx, words);
    let gaps: Vec<(f32, f32)> = lines
        .iter()
        .flat_map(|line| line.words.windows(2))
        .map(|pair| (ctx.word(pair[0]).bbox.right(), ctx.word(pair[1]).bbox.x))
        .filter(|(end, start)| start - end >= size)
        .collect();
    let mut parts = Vec::new();
    let (mut first, mut rest) = (from, words.to_vec());
    for col in from..to {
        let (left, right) = (tracks[col].1, tracks[col + 1].0);
        let (left, right) = (left.min(right) - 0.3 * size, left.max(right) + 0.3 * size);
        let middle = gaps
            .iter()
            .map(|(end, start)| (end + start) / 2.0)
            .find(|middle| (left..=right).contains(middle));
        let Some(cut) = middle else { continue };
        let crossed = |id: &u32| {
            let ink = ctx.word(*id).bbox;
            ink.x < cut && ink.right() > cut
        };
        if rest.iter().any(crossed) {
            continue;
        }
        let (before, after): (Vec<u32>, Vec<u32>) =
            rest.iter().partition(|id| ctx.word(**id).bbox.cx() < cut);
        if before.is_empty() || after.is_empty() {
            continue;
        }
        parts.push((first, col, before));
        (first, rest) = (col + 1, after);
    }
    parts.push((first, to, rest));
    parts
}

/// A single vertically centred stub label next to stacked group headings
/// belongs to the entire header. Keep blanks that lie on just one side.
fn merge_stub(table: &mut TableNode) {
    let heading = table.cells.iter().find(|c| !c.header).map_or(0, |c| c.row);
    if heading < 3
        || !table
            .cells
            .iter()
            .any(|c| c.row == 0 && c.col > 0 && c.colspan > 1)
    {
        return;
    }
    let stub = table.cells.iter().filter(|c| c.header && c.col == 0);
    if stub.clone().any(|c| c.colspan > 1) {
        return;
    }
    let mut filled = stub.filter(|c| !c.words.is_empty());
    let (Some(label), None) = (filled.next(), filled.next()) else {
        return;
    };
    if label.row == 0 || label.row + 1 == heading {
        return;
    }
    let label = label.clone();
    table.cells.retain(|c| !c.header || c.col > 0 || c.row == 0);
    table.cells[0] = TableCell {
        row: 0,
        rowspan: heading,
        ..label
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{PageInput, text::DocStats};

    #[test]
    fn an_amount_is_told_from_a_year_and_a_unit() {
        for text in ["$ 4,466", "(2,010)", "€12.5", "14,351,115", "1,008.5%"] {
            assert!(amount(text), "{text}");
        }
        for text in ["2012", "1.2", "$000", "($)", "31,", "—", "1,2"] {
            assert!(!amount(text), "{text}");
        }
    }

    /// Lines 12 apart, each a string of entries: column, left edge, text.
    fn set(lines: &[&[(usize, f32, &str)]]) -> (PageInput, Vec<Course>) {
        let mut page = PageInput::default();
        let mut courses = Vec::new();
        for (at, line) in lines.iter().enumerate() {
            let baseline = 12. * at as f32;
            let parts = line.iter().map(|&(col, x, text)| {
                let bbox = Rect::new(x, baseline - 7., 5. * text.len() as f32, 7.);
                page.words.push(crate::layout::Word {
                    text: text.into(),
                    bbox,
                    ..Default::default()
                });
                Part {
                    words: vec![page.words.len() as u32 - 1],
                    bbox,
                    from: col,
                    to: col,
                    figure: text.chars().all(|c| c.is_ascii_digit() || c == ','),
                    year: false,
                }
            });
            let parts: Vec<Part> = parts.collect();
            courses.push(Course {
                bbox: union_all(parts.iter().map(|p| p.bbox)),
                parts,
                baseline,
            });
        }
        (page, courses)
    }

    #[test]
    fn a_row_with_an_amount_is_no_part_of_a_heading() {
        let (page, courses) = set(&[
            &[
                (0, 10., "Hathaway"),
                (1, 90., "Class B"),
                (2, 200., "63,866"),
            ],
            &[
                (1, 90., "Class B"),
                (2, 200., "63,866"),
                (3, 250., "133,277"),
            ],
            &[(1, 90., "Money"), (2, 200., "$100,000"), (3, 250., "Other")],
            &[(0, 10., "Issuer"), (1, 90., "Class"), (2, 200., "2025")],
        ]);
        let stats = DocStats::measure(std::iter::once(&page));
        let ctx = Ctx {
            observed: None,
            whole: &[],
            page: &page,
            fonts: &[],
            stats: &stats,
        };
        let counted: Vec<bool> = courses.iter().map(|line| counted(&ctx, line)).collect();
        assert_eq!(counted, [true, true, false, false]);
    }

    #[test]
    fn a_title_begins_a_row_and_the_rest_of_an_entry_does_not() {
        let lines: [&[(usize, f32, &str)]; 7] = [
            &[(0, 10., "Assets:")],
            &[
                (0, 10., "Land"),
                (1, 90., "including"),
                (1, 150., "notes"),
                (2, 200., "12"),
            ],
            // Words set wide apart are one entry, also with a number in it.
            &[(1, 90., "2028"), (1, 150., "and later")],
            &[(1, 90., "Notes")],
            &[(2, 200., "14")],
            &[(0, 10., "Other")],
            &[(0, 10., "Buildings"), (2, 200., "7")],
        ];
        let (page, courses) = set(&lines);
        let stats = DocStats::measure(std::iter::once(&page));
        let ctx = Ctx {
            observed: None,
            whole: &[],
            page: &page,
            fonts: &[],
            stats: &stats,
        };
        let titled = |at: usize| titled(&ctx, &courses[at], &courses[at + 1], 190., 10.);
        assert!(titled(0) && titled(5) && !titled(1));
        let goes_on = |at: usize, step| continued(&ctx, &courses[at], &courses[at + 1], step, 10.);
        assert!(goes_on(1, None));
        // The underline of the entry parts nothing; a line across the row does.
        let ruled = |x, w| {
            let mut page = page.clone();
            page.words.iter_mut().for_each(|w| w.size = 10.);
            page.rules.push(Rect::new(x, 13.4, w, 0.));
            let ctx = Ctx {
                observed: None,
                whole: &[],
                page: &page,
                fonts: &[],
                stats: &stats,
            };
            continued(&ctx, &courses[1], &courses[2], None, 10.)
        };
        assert!(ruled(90., 85.) && !ruled(10., 200.));
        // The next line begins with a capital letter: only its distance tells.
        assert!(!goes_on(2, None) && !goes_on(2, Some(12.)) && goes_on(2, Some(24.)));
        assert!(!goes_on(3, Some(24.)) && !goes_on(4, Some(24.)));
        assert!(unfinished("3.00–") && !unfinished("—") && !unfinished("3.00"));
    }

    #[test]
    fn a_wide_label_above_narrow_values_stays_in_its_column() {
        let page = PageInput::default();
        let stats = DocStats::measure(std::iter::once(&page));
        let ctx = Ctx {
            observed: None,
            whole: &[],
            page: &page,
            fonts: &[],
            stats: &stats,
        };
        let tracks = [(10., 14.), (60., 90.), (110., 145.)];
        let label = |width| reach(&ctx, &Rect::new(10., 60., width, 10.), 10., &[], &tracks);
        assert_eq!(label(46.), (0, 0));
        assert_eq!(label(73.), (0, 1));
    }

    #[test]
    fn a_stub_centred_between_group_headings_spans_the_header() {
        let cell = |row, col, colspan, words| TableCell {
            row,
            col,
            colspan,
            rowspan: 1,
            words,
            header: row < 3,
            rect: Rect::default(),
        };
        let mut table = TableNode {
            rows: 4,
            cols: 3,
            ruled: false,
            modelled: false,
            confidence: 1.,
            bbox: Rect::default(),
            cells: vec![
                cell(0, 0, 1, vec![]),
                cell(0, 1, 2, vec![0]),
                cell(1, 0, 1, vec![1]),
                cell(1, 1, 2, vec![2]),
                cell(2, 0, 1, vec![]),
                cell(2, 1, 1, vec![3]),
                cell(2, 2, 1, vec![4]),
                cell(3, 0, 1, vec![5]),
                cell(3, 1, 1, vec![6]),
                cell(3, 2, 1, vec![7]),
            ],
        };
        let mut distinct = table.clone();
        distinct.cells[0].words.push(8);
        merge_stub(&mut distinct);
        assert_eq!(distinct.cells.len(), 10);
        merge_stub(&mut table);
        assert_eq!(table.cells.len(), 8);
        assert_eq!(table.cells[0].words, [1]);
        assert_eq!(table.cells[0].rowspan, 3);
        let mut ids = table.words().collect::<Vec<_>>();
        ids.sort_unstable();
        assert_eq!(ids, (0..8).collect::<Vec<_>>());
    }
}
