use super::super::Rect;
use super::super::finder::{Field, Sheet};
use super::super::geom::{merge_intervals, quantile, union_all};
use super::super::stripes;
use super::super::text::{Ctx, Line, word_baseline};
use super::refine::{Piece, figure, pieces};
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

fn listing(ctx: &Ctx, strips: &[Vec<Line>]) -> bool {
    let Some((last, rest)) = strips.split_last() else {
        return false;
    };
    let Some(first) = rest
        .iter()
        .max_by_key(|strip| strip.iter().map(|l| l.text(ctx).len()).sum::<usize>())
    else {
        return false;
    };
    let folios: Vec<Option<usize>> = last
        .iter()
        .map(|line| {
            let text = line.text(ctx);
            let text = text.trim();
            text.parse()
                .ok()
                .or_else(|| text.chars().all(|c| "ivxlc".contains(c)).then_some(0))
        })
        .collect();
    let known: Vec<usize> = folios.iter().copied().flatten().collect();
    let worded = first
        .iter()
        .filter(|line| line.text(ctx).chars().filter(|c| c.is_alphabetic()).count() >= 3)
        .count();
    known.len() >= 3
        && known.len() * 10 >= folios.len() * 9
        && worded * 10 >= first.len() * 7
        && known.windows(2).filter(|w| w[0] > w[1]).count() * 10 <= known.len()
        && known.last() > known.first()
}

fn reach(
    ctx: &Ctx,
    piece: &Rect,
    size: f32,
    others: &[(f32, f32)],
    tracks: &[(f32, f32)],
) -> (usize, usize) {
    let (from, to) = (piece.x, piece.right());
    let slack = (0.25 * (to - from)).min(size);
    let touched = |from: f32, to: f32| {
        let first = tracks.iter().position(|t| t.1 >= from).unwrap_or(0);
        let last = tracks.iter().rposition(|t| t.0 <= to).unwrap_or(first);
        (first.min(last), last.max(first))
    };
    let own = touched(from + slack, to - slack);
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
            let (first, last) = touched(line.x + slack, line.right() - slack);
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

fn split(ctx: &Ctx, piece: &Piece, breaks: impl IntoIterator<Item = usize>) -> Vec<Piece> {
    let mut parts = Vec::new();
    let mut start = 0;
    for end in breaks.into_iter().chain([piece.words.len()]) {
        let words = piece.words[start..end].to_vec();
        let anchor = words[1..].iter().fold(ctx.word(words[0]).bbox, |all, &id| {
            all.union(&ctx.word(id).bbox)
        });
        parts.push(Piece {
            words,
            anchor,
            size: piece.size,
        });
        start = end;
    }
    parts
}

fn squeezed(ctx: &Ctx, piece: &Piece, gutters: &[(f32, f32)]) -> Option<Vec<Piece>> {
    let mut breaks: Vec<usize> = Vec::new();
    for gutter in gutters {
        if gutter.1 <= piece.anchor.x + piece.size || gutter.1 >= piece.anchor.right() {
            continue;
        }
        breaks
            .push((1..piece.words.len()).find(|&i| {
                (ctx.word(piece.words[i]).bbox.x - gutter.1).abs() < 0.3 * piece.size
            })?);
    }
    if breaks.len() < 2 {
        return None;
    }
    Some(split(ctx, piece, breaks))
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
            let ink = piece
                .words
                .iter()
                .fold(piece.anchor, |all, &id| all.union(&ctx.word(id).bbox));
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
        for mut row in rows.into_values() {
            if let [(_, _, piece)] = row.pieces.as_slice()
                && let Some(parts) = squeezed(ctx, piece, &gutters)
            {
                row.pieces = parts
                    .into_iter()
                    .map(|part| (part.anchor.x, part.anchor.right(), part))
                    .collect();
            }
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
    fn amounts(&self) -> usize {
        let figures = self.parts.iter().filter(|part| part.figure && !part.year);
        figures.count()
    }

    fn valued(&self) -> bool {
        let values = self.parts.iter().filter(|part| part.from > 0);
        let figures = values.clone().filter(|part| part.figure && !part.year);
        let figures = figures.count();
        figures >= 2 && 2 * figures >= values.count()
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
        let mut depth = depth(&crowns);
        let heavy = |part: &Part| {
            let mut fonts = part.words.iter().map(|&id| ctx.font(id));
            fonts.all(|font| font.is_some_and(|font| font.bold))
        };
        while let Some([above, own, next, ..]) = self.courses.get(depth.wrapping_sub(1)..) {
            let values = next.parts.iter().filter(|part| part.from > 0);
            let named = own.parts.len() >= 2 && 2 * own.parts.len() >= self.tracks.len();
            if !named
                || !above.parts.iter().chain(&own.parts).all(heavy)
                || own.parts.iter().any(|part| part.figure)
                || values.clone().count() == 0
                || !values.clone().all(|part| part.figure && !heavy(part))
            {
                break;
            }
            depth += 1;
        }
        depth = self.worded(ctx, depth).unwrap_or(depth);
        let print = |part: &Part| {
            let text: String = part
                .words
                .iter()
                .flat_map(|&id| ctx.word(id).text.chars())
                .collect();
            let places = text.rfind('.').map_or(0, |at| {
                let after = text[at + 1..].chars();
                after.take_while(char::is_ascii_digit).count()
            });
            (
                text.contains(['$', '€', '£', '¥']),
                text.contains('%'),
                places,
            )
        };
        let alike = |course: &Course, next: &Course| {
            let amounts = course.parts.iter().filter(|part| {
                let own = print(part);
                let below = next
                    .parts
                    .iter()
                    .find(|other| other.from == part.from && other.to == part.to);
                part.figure
                    && !part.year
                    && own != (false, false, 0)
                    && below.is_some_and(|below| below.figure && print(below) == own)
            });
            amounts.count()
        };
        (1..depth.min(self.courses.len().saturating_sub(1)))
            .find(|&at| {
                let count = alike(&self.courses[at], &self.courses[at + 1]);
                count >= 3 && 2 * count >= self.courses[at].parts.len()
            })
            .unwrap_or(depth)
    }

    fn worded(&self, ctx: &Ctx, depth: usize) -> Option<usize> {
        let start = (depth..self.courses.len()).find(|&at| self.valued(at))?;
        (start > depth
            && start - depth <= 6
            && self.courses[depth..start].iter().all(|c| c.amounts() == 0)
            && self.named(ctx, start - 1))
        .then_some(start)
    }

    fn valued(&self, at: usize) -> bool {
        let next = &self.courses[at..self.courses.len().min(at + 4)];
        let count = next.iter().filter(|course| course.valued()).count();
        self.courses[at].valued() && count * 4 >= 3 * next.len()
    }

    fn named(&self, ctx: &Ctx, at: usize) -> bool {
        let course = &self.courses[at];
        let filled: usize = course.parts.iter().map(|p| p.to - p.from + 1).sum();
        let mut texts = course.labels(ctx);
        texts.retain(|label| label.0 > 0);
        let count = texts.len();
        let lettered = texts.iter().all(|(_, _, text)| {
            let letters = text.chars().filter(|c| c.is_alphabetic());
            letters.count() >= 2
        });
        texts.sort_by(|a, b| a.2.cmp(&b.2));
        texts.dedup_by(|a, b| a.2 == b.2);
        count >= 2
            && lettered
            && texts.len() >= 2
            && 2 * texts.len() >= count
            && 2 * filled >= self.tracks.len()
    }

    fn renamed(&self, ctx: &Ctx, head: usize) -> Vec<usize> {
        let mut starts = Vec::new();
        let mut top = head;
        for at in head + 1..self.courses.len() {
            let rows = self.courses[top..at].iter().filter(|c| c.valued()).count();
            if rows < 3 || !self.valued(at) || !self.named(ctx, at - 1) {
                continue;
            }
            let above = |course: &Course| {
                let opened = course.parts.iter().any(|part| part.from == 0);
                let texts = course.parts.iter().any(|part| !part.figure);
                course.amounts() == 0 || course.amounts() == 1 && !opened && texts
            };
            let block = self.courses[top..at].iter().rev().take_while(|c| above(c));
            starts.push(at - block.count());
            top = at;
        }
        starts
    }

    fn loosen(&mut self, ctx: &Ctx, head: usize) {
        let size = self.size;
        let mut inks: Vec<Option<Rect>> = vec![None; self.tracks.len()];
        for part in self.courses[head..].iter().flat_map(|c| &c.parts) {
            if part.from == part.to {
                let ink = &mut inks[part.from];
                *ink = Some(ink.map_or(part.bbox, |ink| ink.union(&part.bbox)));
            }
        }
        let mut below = inks.clone();
        for course in self.courses[..head].iter_mut().rev() {
            let mut parts = Vec::with_capacity(course.parts.len());
            let mut kinds = [true; 3];
            for part in &course.parts {
                let mut homes: Vec<Vec<u32>> = vec![Vec::new(); part.to - part.from + 1];
                for &id in &part.words {
                    let x = ctx.word(id).bbox.cx();
                    let past = self.tracks[part.from + 1..=part.to]
                        .iter()
                        .zip(&self.tracks[part.from..part.to])
                        .filter(|(next, own)| (own.1 + next.0) / 2.0 < x);
                    homes[past.count()].push(id);
                }
                if homes.len() == 1 || homes.iter().any(Vec::is_empty) {
                    parts.push((part.from, part.to, part.bbox, part.words.clone()));
                    continue;
                }
                for (at, words) in homes.into_iter().enumerate() {
                    let track = part.from + at;
                    let bbox = union_all(words.iter().map(|&id| ctx.word(id).bbox));
                    let apart = below[track].map(|under| {
                        [
                            bbox.x - under.x,
                            bbox.cx() - under.cx(),
                            bbox.right() - under.right(),
                        ]
                    });
                    for (at, kind) in kinds.iter_mut().enumerate() {
                        *kind &= apart.is_some_and(|apart| apart[at].abs() < 0.35 * size);
                    }
                    parts.push((track, track, bbox, words));
                }
            }
            if course.parts.len() >= 3 && kinds.contains(&true) && parts.len() > course.parts.len()
            {
                course.parts = parts
                    .into_iter()
                    .map(|(from, to, bbox, words)| Part {
                        bbox,
                        from,
                        to,
                        figure: false,
                        year: year(ctx, &words),
                        words,
                    })
                    .collect();
            }
            below.clone_from(&inks);
            for part in course.parts.iter().filter(|part| part.from == part.to) {
                below[part.from] = Some(part.bbox);
            }
        }
    }

    fn fenced(&mut self, ctx: &Ctx, head: usize) {
        let area = self.bbox.grow(2.0 * self.size);
        for at in 1..head.min(self.courses.len()) {
            let (upper, lower) = self.courses.split_at_mut(at);
            let (upper, lower) = (&mut upper[at - 1], &lower[0]);
            let mut fences: Vec<f32> = ctx
                .page
                .rules
                .iter()
                .filter(|r| r.w <= 1.5 && r.y < upper.bbox.cy() && r.bottom() > lower.bbox.cy())
                .map(|r| r.cx())
                .filter(|x| *x > area.x && *x < area.right())
                .collect();
            fences.sort_by(f32::total_cmp);
            let inner = |x: &&f32| **x > self.bbox.x && **x < self.bbox.right();
            if !fences.iter().any(|x| inner(&x)) {
                continue;
            }
            for pair in fences.windows(2) {
                let within = |bbox: &Rect| bbox.x > pair[0] && bbox.right() < pair[1];
                let boxes = upper.parts.iter().map(|part| part.bbox);
                let inside: Vec<Rect> = boxes.filter(within).collect();
                let held = inside.len();
                let apart = |pair: &[Rect]| pair[1].x - pair[0].right() > 1.5 * self.size;
                let under: Vec<&Part> = lower
                    .parts
                    .iter()
                    .filter(|part| within(&part.bbox))
                    .collect();
                let (Some(first), Some(last)) = (under.first(), under.last()) else {
                    continue;
                };
                if held == 0 || under.len() <= held || inside.windows(2).any(apart) {
                    continue;
                }
                let (from, to) = (first.from, last.to);
                let start = upper.parts.iter().position(|part| within(&part.bbox));
                let start = start.unwrap_or_default();
                let joined: Vec<Part> = upper.parts.drain(start..start + held).collect();
                let bbox = union_all(joined.iter().map(|part| part.bbox));
                let words: Vec<u32> = joined.into_iter().flat_map(|part| part.words).collect();
                upper.parts.insert(
                    start,
                    Part {
                        bbox,
                        from,
                        to,
                        figure: false,
                        year: year(ctx, &words),
                        words,
                    },
                );
            }
        }
    }

    fn unwrap(&mut self, ctx: &Ctx, mut head: usize, seams: &mut Vec<f32>) -> usize {
        let size = self.size;
        for at in (0..head.saturating_sub(1)).rev() {
            let (upper, lower) = self.courses.split_at_mut(at + 1);
            let (upper, lower) = (&mut upper[at], &mut lower[0]);
            let broken: Vec<Option<usize>> = lower
                .parts
                .iter()
                .map(|part| {
                    let mut over = (0..upper.parts.len())
                        .filter(|&i| upper.parts[i].bbox.overlap_x(&part.bbox) > 0.0);
                    let home = over.next().filter(|_| over.next().is_none())?;
                    let above = &upper.parts[home];
                    let last = &ctx.word(above.words[above.words.len() - 1]).text;
                    (last.len() > 1
                        && last.ends_with('-')
                        && part.bbox.y - above.bbox.bottom() < 0.8 * size)
                        .then_some(home)
                })
                .collect();
            if !broken.is_empty() && broken.iter().all(Option::is_some) {
                for (part, home) in lower.parts.drain(..).zip(broken.into_iter().flatten()) {
                    let above = &mut upper.parts[home];
                    above.words.extend(part.words);
                    above.bbox = above.bbox.union(&part.bbox);
                }
                upper.bbox = upper.bbox.union(&lower.bbox);
                self.courses.remove(at + 1);
                seams.remove(at);
                head -= 1;
                continue;
            }
            let opens = |part: &Part| ctx.word(part.words[0]).text.starts_with('(');
            let units = lower.parts.iter().filter(|part| opens(part)).count() >= 2;
            let homes: Vec<Option<usize>> = upper
                .parts
                .iter()
                .map(|part| {
                    let mut under = (0..lower.parts.len())
                        .filter(|&i| lower.parts[i].bbox.overlap_x(&part.bbox) > 0.0);
                    let home = under.next().filter(|_| under.next().is_none())?;
                    let next = &lower.parts[home];
                    let (a, b) = (&part.bbox, &next.bbox);
                    let near = |x: f32, y: f32| (x - y).abs() < 0.35 * size;
                    let aligned =
                        near(a.x, b.x) || near(a.right(), b.right()) || near(a.cx(), b.cx());
                    let ruled = ctx.page.rules.iter().any(|r| {
                        r.h <= 1.5
                            && r.cy() > a.cy()
                            && r.cy() < b.cy()
                            && r.overlap_x(a) > 0.5 * a.w.min(b.w)
                    });
                    let last = &ctx.word(part.words[part.words.len() - 1]).text;
                    let texts = last.ends_with('-')
                        || !part.figure && !part.year && (!next.figure || next.year);
                    (texts
                        && aligned
                        && !ruled
                        && !(units && opens(next))
                        && (part.from, part.to) == (next.from, next.to)
                        && b.y - a.bottom() < 0.8 * size)
                        .then_some(home)
                })
                .collect();
            if homes.iter().any(Option::is_none) {
                continue;
            }
            for (part, home) in upper.parts.drain(..).zip(homes.into_iter().flatten()) {
                let next = &mut lower.parts[home];
                next.words.splice(0..0, part.words);
                next.bbox = next.bbox.union(&part.bbox);
            }
            lower.bbox = lower.bbox.union(&upper.bbox);
            self.courses.remove(at);
            seams.remove(at);
            head -= 1;
        }
        head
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
            .unwrap_or_else(|| self.renamed(ctx, head));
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
            .filter(|c| {
                let own = |(at, part): (usize, &Part)| part.from == at && part.to == at;
                c.parts.len() == cols && c.parts.iter().enumerate().all(own)
            })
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

pub(crate) fn parted(
    ctx: &Ctx,
    sheet: &Sheet,
    fields: &[Field],
    table: &TableNode,
    available: &[bool],
) -> Vec<TableNode> {
    let mut held = vec![false; ctx.page.words.len()];
    table.words().for_each(|id| held[id as usize] = true);
    let within = |field: &&Field| {
        let words = field.pieces.iter().flat_map(|&at| &sheet.pieces[at].words);
        field.likely >= 0.8 && words.into_iter().all(|&id| held[id as usize])
    };
    let known = table.words().count();
    let whole = fields.iter().find(|field| {
        let words = || field.pieces.iter().flat_map(|&at| &sheet.pieces[at].words);
        field.likely >= 0.8
            && 10 * field.words > 11 * known
            && words().filter(|id| held[**id as usize]).count() == known
            && words().filter(|id| !held[**id as usize]).all(|id| {
                let bbox = &ctx.word(*id).bbox;
                available[*id as usize]
                    && !ctx.page.regions.iter().flatten().any(|r| {
                        (r.table.is_some() || r.score > 0.6) && r.bbox.contains_center(bbox)
                    })
            })
    });
    if let Some(field) = whole {
        let wider = from_field(ctx, sheet, field);
        if wider.iter().map(|t| t.flaws(ctx)).sum::<usize>() <= table.flaws(ctx) {
            return wider;
        }
    }
    let inside: Vec<&Field> = fields.iter().filter(within).collect();
    let words: usize = inside.iter().map(|field| field.words).sum();
    if inside.len() < 2 || words < table.words().count() {
        return Vec::new();
    }
    let parts: Vec<Vec<TableNode>> = inside
        .iter()
        .map(|field| from_field(ctx, sheet, field))
        .collect();
    let flaws = |table: &TableNode| table.flaws(ctx);
    if parts.iter().any(Vec::is_empty)
        || parts.iter().flatten().map(flaws).sum::<usize>() > table.flaws(ctx)
        || parts.iter().flatten().flat_map(|t| t.words()).count() < words
    {
        return Vec::new();
    }
    parts.into_iter().flatten().collect()
}

pub(crate) fn sounder(ctx: &Ctx, table: &TableNode) -> Vec<TableNode> {
    let flaws = table.flaws(ctx);
    if flaws == 0 {
        return Vec::new();
    }
    let other = rebuilt(ctx, table);
    let held: usize = other.iter().map(|table| table.words().count()).sum();
    if held < table.words().count()
        || 2 * other.iter().map(|t| t.flaws(ctx)).sum::<usize>() >= flaws
    {
        return Vec::new();
    }
    other
}

fn assemble(ctx: &Ctx, mut plan: Plan, likely: f32) -> Option<TableNode> {
    let cols = plan.tracks.len();
    let zones = stripes::zones(ctx.page, &[], ctx.stats.body);
    let mut seams: Vec<f32> = plan
        .seams(ctx)
        .iter()
        .map(super::super::judge::seam)
        .collect();
    let head = plan.head(ctx);
    let head = if head == plan.courses.len() { 1 } else { head };
    for (at, (seam, pair)) in seams.iter_mut().zip(plan.courses.windows(2)).enumerate() {
        let stacked = pair[1].parts.iter().filter(|part| {
            let above = pair[0]
                .parts
                .iter()
                .find(|other| other.from == part.from && other.to == part.to);
            part.figure && above.is_some_and(|above| above.figure)
        });
        if at >= head && stacked.count() >= 2
            || stripes::parted(&zones, &pair[0].bbox, &pair[1].bbox)
        {
            *seam = 0.0;
        }
    }
    plan.loosen(ctx, head);
    let head = plan.unwrap(ctx, head, &mut seams);
    for course in &mut plan.courses[..head] {
        let inks: Vec<(f32, f32)> = course
            .parts
            .iter()
            .map(|p| (p.bbox.x, p.bbox.right()))
            .collect();
        for part in &mut course.parts {
            (part.from, part.to) = reach(ctx, &part.bbox, plan.size, &inks, &plan.tracks);
        }
    }
    plan.fenced(ctx, head);
    let mut rows: Vec<Vec<(usize, usize, Vec<u32>)>> = Vec::new();
    let mut heading = 0;
    for (at, course) in plan.courses.iter().enumerate() {
        let joined = at > 0
            && at != head
            && seams[at - 1] > 0.5
            && rows.last().is_some_and(|row| {
                let spans: Vec<(usize, usize)> = row.iter().map(|c| (c.0, c.1)).collect();
                fits(&spans, course)
            });
        if !joined {
            rows.push(Vec::new());
        }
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
        for (from, to, words) in held.drain(..) {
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
    Some(table)
}
