mod aligned;

use super::geom::union_all;
use super::lattice::Grid;
use super::text::{Ctx, leader, sentence_end, word_baseline, word_size};
use super::{PageInput, Rect};
use std::ops::Range;

pub const FIRST: usize = 94;
pub const SECOND: usize = FIRST + 34;

const REACH: usize = 3;
const FAR: f32 = 40.0;
const MOST_RULES: usize = 2000;

#[derive(Clone, Default)]
struct Tally {
    chars: usize,
    digits: usize,
    letters: usize,
    upper: usize,
    bold: usize,
}

pub struct Piece {
    pub bbox: Rect,
    pub words: Vec<u32>,
    pub line: usize,
    size: f32,
    baseline: f32,
    tally: Tally,
    figure: bool,
    opens_low: bool,
    ends: bool,
    dotted: bool,
}

struct Line {
    pieces: Range<usize>,
    bbox: Rect,
    baseline: f32,
    size: f32,
    figures: f32,
}

pub struct Sheet {
    pub pieces: Vec<Piece>,
    lines: Vec<Line>,
    width: f32,
    height: f32,
    body: f32,
}

fn flag(value: bool) -> f32 {
    f32::from(u8::from(value))
}

fn share(part: usize, whole: usize) -> f32 {
    part as f32 / whole.max(1) as f32
}

fn piece(ctx: &Ctx, words: Vec<u32>, line: usize) -> Piece {
    let mut tally = Tally::default();
    let mut size = 0.0f32;
    let mut baseline = 0.0f32;
    for &id in &words {
        let word = ctx.word(id);
        size = size.max(word_size(word));
        baseline += word_baseline(word);
        let mut chars = 0;
        for c in word.text.chars() {
            chars += 1;
            tally.digits += usize::from(c.is_numeric());
            tally.letters += usize::from(c.is_alphabetic());
            tally.upper += usize::from(c.is_uppercase());
        }
        tally.chars += chars;
        tally.bold += if ctx.font(id).is_some_and(|font| font.bold) {
            chars
        } else {
            0
        };
    }
    let first = words.first().map_or("", |&id| ctx.word(id).text.as_str());
    let last = words.last().map_or("", |&id| ctx.word(id).text.as_str());
    Piece {
        bbox: union_all(words.iter().map(|&id| ctx.word(id).bbox)),
        line,
        size: size.max(1.0),
        baseline: baseline / words.len().max(1) as f32,
        figure: (tally.digits > 0 && tally.digits * 2 >= tally.letters)
            || matches!(first, "-" | "–" | "—" | "$" | "€" | "£"),
        opens_low: first.chars().next().is_some_and(char::is_lowercase),
        ends: sentence_end(last),
        dotted: leader(first) || leader(last),
        tally,
        words,
    }
}

impl Sheet {
    pub(crate) fn cut(ctx: &Ctx, usable: &[bool]) -> Self {
        let mut words: Vec<(f32, f32, u32)> = (0..ctx.page.words.len() as u32)
            .filter(|&id| usable[id as usize])
            .map(|id| {
                let word = ctx.word(id);
                (word_baseline(word), word_size(word), id)
            })
            .collect();
        words.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
        let mut rows: Vec<Vec<u32>> = Vec::new();
        let mut anchor = f32::MIN;
        for (baseline, size, id) in words {
            match rows.last_mut() {
                Some(row) if baseline - anchor <= 0.3 * size => row.push(id),
                _ => {
                    anchor = baseline;
                    rows.push(vec![id]);
                }
            }
        }
        let mut pieces: Vec<Piece> = Vec::new();
        let mut lines = Vec::with_capacity(rows.len());
        for mut row in rows {
            row.sort_by(|a, b| ctx.word(*a).bbox.x.total_cmp(&ctx.word(*b).bbox.x));
            let start = pieces.len();
            let mut run: Vec<u32> = Vec::new();
            let mut reach = f32::MIN;
            for id in row {
                let word = ctx.word(id);
                if !run.is_empty() && word.bbox.x - reach > word_size(word) {
                    pieces.push(piece(ctx, std::mem::take(&mut run), lines.len()));
                    reach = f32::MIN;
                }
                reach = reach.max(word.bbox.right());
                run.push(id);
            }
            pieces.push(piece(ctx, run, lines.len()));
            let own = &pieces[start..];
            lines.push(Line {
                bbox: union_all(own.iter().map(|p| p.bbox)),
                baseline: own.iter().map(|p| p.baseline).sum::<f32>() / own.len() as f32,
                size: own.iter().map(|p| p.size).fold(1.0, f32::max),
                figures: share(own.iter().filter(|p| p.figure).count(), own.len()),
                pieces: start..pieces.len(),
            });
        }
        Self {
            pieces,
            lines,
            width: ctx.page.width.max(1.0),
            height: ctx.page.height.max(1.0),
            body: ctx.stats.body.max(1.0),
        }
    }

    fn near(&self, line: usize, step: isize) -> Option<&Line> {
        line.checked_add_signed(step)
            .and_then(|at| self.lines.get(at))
    }

    fn over(&self, piece: &Piece, step: isize) -> Option<usize> {
        self.near(piece.line, step)?
            .pieces
            .clone()
            .map(|at| {
                let other = &self.pieces[at].bbox;
                (
                    at,
                    other.right().min(piece.bbox.right()) - other.x.max(piece.bbox.x),
                )
            })
            .filter(|(_, shared)| *shared > 0.0)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(at, _)| at)
    }

    pub(crate) fn first(
        &self,
        page: &PageInput,
        grids: &[Grid],
        captions: &[(Rect, bool)],
    ) -> Vec<[f32; FIRST]> {
        let level: Vec<&Rect> = page
            .rules
            .iter()
            .filter(|r| r.h <= 1.5 && r.w >= 6.0)
            .take(MOST_RULES)
            .collect();
        let upright: Vec<&Rect> = page
            .rules
            .iter()
            .filter(|r| r.w <= 1.5 && r.h >= 4.0)
            .take(MOST_RULES)
            .collect();
        let shades: Vec<&Rect> = page
            .fills
            .iter()
            .filter(|r| r.area() < 0.5 * self.width * self.height && r.h >= 4.0)
            .take(MOST_RULES)
            .collect();
        let chars: usize = self.pieces.iter().map(|p| p.tally.chars).sum();
        let digits: usize = self.pieces.iter().map(|p| p.tally.digits).sum();
        let many = self.lines.iter().filter(|l| l.pieces.len() >= 3).count();
        let ink = union_all(self.lines.iter().map(|l| l.bbox));
        self.pieces
            .iter()
            .enumerate()
            .map(|(index, own)| {
                let line = &self.lines[own.line];
                let em = own.size;
                let bbox = &own.bbox;
                let left = (index > line.pieces.start).then(|| &self.pieces[index - 1]);
                let right = (index + 1 < line.pieces.end).then(|| &self.pieces[index + 1]);
                let written: f32 = self.pieces[line.pieces.clone()]
                    .iter()
                    .map(|p| p.bbox.w)
                    .sum();
                let mut traits = vec![
                    (line.pieces.len() as f32).min(20.0),
                    left.map_or(FAR, |l| ((bbox.x - l.bbox.right()) / em).min(FAR)),
                    right.map_or(FAR, |r| ((r.bbox.x - bbox.right()) / em).min(FAR)),
                    bbox.w / self.width,
                    bbox.x / self.width,
                    bbox.right() / self.width,
                    bbox.cy() / self.height,
                    em / self.body,
                    share(own.tally.bold, own.tally.chars),
                    (own.tally.chars as f32).min(200.0),
                    (own.words.len() as f32).min(40.0),
                    share(own.tally.digits, own.tally.chars),
                    share(own.tally.letters, own.tally.chars),
                    share(own.tally.upper, own.tally.letters),
                    flag(own.ends),
                    flag(own.opens_low),
                    flag(own.figure),
                    flag(own.dotted),
                    written / line.bbox.w.max(1.0),
                    line.bbox.w / self.width,
                    line.figures,
                    (index - line.pieces.start) as f32 / line.pieces.len() as f32,
                    (bbox.x - ink.x) / em,
                    (ink.right() - bbox.right()) / em,
                    left.map_or(-1.0, |l| flag(l.figure)),
                    right.map_or(-1.0, |r| flag(r.figure)),
                ];
                let (mut lefts, mut rights, mut middles) = (0.0, 0.0, 0.0);
                for step in 1..=REACH as isize {
                    for step in [-step, step] {
                        let Some(other) = self.near(own.line, step) else {
                            traits.extend([FAR, -1.0, -1.0, -1.0, -1.0, -1.0, -1.0]);
                            continue;
                        };
                        let beside = |of: fn(&Rect) -> f32| {
                            other
                                .pieces
                                .clone()
                                .map(|at| (of(&self.pieces[at].bbox) - of(bbox)).abs() / em)
                                .fold(FAR, f32::min)
                        };
                        let (l, r, m) = (beside(|b| b.x), beside(Rect::right), beside(Rect::cx));
                        lefts += flag(l < 0.35);
                        rights += flag(r < 0.35);
                        middles += flag(m < 0.35);
                        let over = self.over(own, step).map(|at| &self.pieces[at]);
                        traits.extend([
                            ((other.baseline - line.baseline).abs() / em).min(FAR),
                            (other.pieces.len() as f32).min(20.0),
                            l.min(r).min(m).min(10.0),
                            other.figures,
                            over.map_or(-1.0, |p| (p.tally.chars as f32).min(200.0)),
                            over.map_or(-1.0, |p| flag(p.figure)),
                            other.size / em,
                        ]);
                    }
                }
                traits.extend([lefts, rights, middles]);
                let across = |r: &&&Rect| r.x <= bbox.cx() && r.right() >= bbox.cx();
                let above = level
                    .iter()
                    .filter(across)
                    .filter(|r| r.cy() < bbox.cy())
                    .min_by(|a, b| b.cy().total_cmp(&a.cy()));
                let below = level
                    .iter()
                    .filter(across)
                    .filter(|r| r.cy() >= bbox.cy())
                    .min_by(|a, b| a.cy().total_cmp(&b.cy()));
                let aside = |after: bool| {
                    upright
                        .iter()
                        .filter(|r| r.y <= bbox.cy() && r.bottom() >= bbox.cy())
                        .map(|r| {
                            if after {
                                r.x - bbox.right()
                            } else {
                                bbox.x - r.right()
                            }
                        })
                        .filter(|gap| *gap > -0.5 * em)
                        .fold(FAR * em, f32::min)
                        / em
                };
                let grid = grids
                    .iter()
                    .filter(|g| g.bbox.contains_center(bbox))
                    .min_by(|a, b| a.bbox.area().total_cmp(&b.bbox.area()));
                traits.extend([
                    above.map_or(FAR, |r| ((bbox.y - r.cy()) / em).min(FAR)),
                    above.map_or(0.0, |r| r.w / self.width),
                    below.map_or(FAR, |r| ((r.cy() - bbox.bottom()) / em).min(FAR)),
                    below.map_or(0.0, |r| r.w / self.width),
                    (level.iter().filter(across).count() as f32).min(60.0),
                    aside(false),
                    aside(true),
                    flag(shades.iter().any(|r| r.contains_center(bbox))),
                    grid.map_or(0.0, |g| (g.rows as f32).min(60.0)),
                    grid.map_or(0.0, |g| (g.cols as f32).min(30.0)),
                    grid.map_or(0.0, |g| flag(g.rows_only)),
                    grid.map_or(0.0, |g| g.bbox.area() / (self.width * self.height)),
                    share(self.pieces.len(), self.lines.len()),
                    share(many, self.lines.len()),
                    share(digits, chars),
                    (self.lines.len() as f32).min(200.0),
                    (upright.len() as f32).min(100.0),
                    (level.len() as f32).min(100.0),
                    line.bbox.x / self.width,
                ]);
                for figure in [false, true] {
                    for below in [false, true] {
                        let gap = captions
                            .iter()
                            .filter(|(anchor, drawn)| {
                                *drawn == figure
                                    && anchor.x < line.bbox.right() + 4.0 * em
                                    && anchor.right() > line.bbox.x - 4.0 * em
                            })
                            .map(|(anchor, _)| {
                                if below {
                                    anchor.y - bbox.cy()
                                } else {
                                    bbox.cy() - anchor.bottom()
                                }
                            })
                            .filter(|gap| *gap > 0.0)
                            .fold(f32::MAX, f32::min);
                        traits.push((gap / em).min(2.0 * FAR));
                    }
                }
                traits.try_into().expect("the traits are counted")
            })
            .collect()
    }

    pub fn second(&self, first: &[[f32; FIRST]], likely: &[f32]) -> Vec<[f32; SECOND]> {
        let mean = |line: &Line| {
            likely[line.pieces.clone()].iter().sum::<f32>() / line.pieces.len().max(1) as f32
        };
        let means: Vec<f32> = self.lines.iter().map(mean).collect();
        let total = likely.iter().sum::<f32>() / likely.len().max(1) as f32;
        self.pieces
            .iter()
            .enumerate()
            .map(|(index, own)| {
                let line = &self.lines[own.line];
                let window = |reach: usize| {
                    let from = own.line.saturating_sub(reach);
                    let to = (own.line + reach + 1).min(means.len());
                    means[from..to].iter().sum::<f32>() / (to - from) as f32
                };
                let side = |after: bool, reach: usize| {
                    let range = if after {
                        own.line + 1..(own.line + 1 + reach).min(means.len())
                    } else {
                        own.line.saturating_sub(reach)..own.line
                    };
                    let count = range.len().max(1) as f32;
                    means[range].iter().sum::<f32>() / count
                };
                let peak = likely[line.pieces.clone()]
                    .iter()
                    .copied()
                    .fold(0.0, f32::max);
                let mut traits = first[index].to_vec();
                traits.extend([
                    likely[index],
                    means[own.line],
                    peak,
                    if index > line.pieces.start {
                        likely[index - 1]
                    } else {
                        -1.0
                    },
                    if index + 1 < line.pieces.end {
                        likely[index + 1]
                    } else {
                        -1.0
                    },
                    window(2),
                    window(5),
                    window(10),
                    total,
                    side(false, 3),
                    side(true, 3),
                    side(false, 8),
                    side(true, 8),
                    0.0,
                ]);
                for step in 1..=5isize {
                    for step in [-step, step] {
                        let at = own.line.checked_add_signed(step);
                        traits.push(at.and_then(|at| means.get(at)).copied().unwrap_or(-1.0));
                        traits.push(self.over(own, step).map_or(-1.0, |at| likely[at]));
                    }
                }
                traits.try_into().expect("the traits are counted")
            })
            .collect()
    }
}

pub const JOINT: usize = 48;
pub const SIDE: usize = 30;

pub struct Side {
    pub left: Rect,
    pub right: Rect,
    pub traits: [f32; SIDE],
}
const HOT: f32 = 0.45;
const WARM: f32 = 0.15;

pub struct Band {
    pub bbox: Rect,
    pub pieces: Vec<usize>,
    pub line: usize,
}

struct Group {
    bands: Vec<usize>,
    bbox: Rect,
}

/// A single line that stands inside the area of one larger field is part of
/// it, as the upper half of a wrapped entry in the last row. A reference mark
/// raised above a line of the field is no line.
fn absorbed(mut groups: Vec<Group>, raised: impl Fn(&Group, &Group) -> bool) -> Vec<Group> {
    let mut at = 0;
    while at < groups.len() {
        let line = &groups[at];
        let around = |other: &Group| {
            other.bands.len() > 1
                && !raised(line, other)
                && line.bbox.x >= other.bbox.x - 1.0
                && line.bbox.right() <= other.bbox.right() + 1.0
                && line.bbox.cy() > other.bbox.y
                && line.bbox.cy() < other.bbox.bottom()
        };
        let homes: Vec<usize> = (0..groups.len())
            .filter(|&other| other != at && around(&groups[other]))
            .collect();
        let ([home], 1) = (homes.as_slice(), line.bands.len()) else {
            at += 1;
            continue;
        };
        let home = *home - usize::from(*home > at);
        let line = groups.remove(at);
        groups[home].bands.extend(line.bands);
        groups[home].bands.sort_unstable();
    }
    groups
}

pub struct Joint {
    pub above: Rect,
    pub below: Rect,
    pub traits: [f32; JOINT],
}

pub struct Field {
    pub bbox: Rect,
    pub pieces: Vec<usize>,
    pub words: usize,
    pub likely: f32,
}

impl Sheet {
    fn bands(&self, likely: &[f32], mut beside: impl FnMut(Side) -> bool) -> Vec<Band> {
        let mut bands = Vec::new();
        for (line, own) in self.lines.iter().enumerate() {
            // Keep uncertain labels beside a strong cell. Numeric fragments
            // and entirely weak rows also need a repeated column anchor.
            let strong = own.pieces.clone().any(|i| likely[i] > HOT);
            let supported = own.pieces.clone().filter(|&i| likely[i] >= WARM).count();
            let hot: Vec<usize> = own
                .pieces
                .clone()
                .filter(|&at| {
                    if likely[at] > HOT {
                        return true;
                    }
                    if likely[at] < WARM || supported < 2 {
                        return false;
                    }
                    let p = &self.pieces[at];
                    if strong && p.tally.letters > 0 {
                        return true;
                    }
                    let aligned = |i: usize| {
                        let q = &self.pieces[i];
                        let eps = p.size.max(q.size) * 0.6;
                        (p.bbox.x - q.bbox.x).abs() < eps
                            || (p.bbox.right() - q.bbox.right()).abs() < eps
                            || (p.bbox.cx() - q.bbox.cx()).abs() < eps
                    };
                    (line.saturating_sub(REACH)..(line + REACH + 1).min(self.lines.len()))
                        .filter(|&r| {
                            r != line
                                && (self.lines[r].baseline - own.baseline).abs() < 6.0 * own.size
                                && self.lines[r]
                                    .pieces
                                    .clone()
                                    .any(|i| likely[i] >= WARM && aligned(i))
                        })
                        .count()
                        >= 2
                })
                .collect();
            if !strong && hot.len() < 2 {
                continue;
            }

            let mut pieces: Vec<usize> = Vec::new();
            for (k, &at) in hot.iter().enumerate() {
                if k > 0
                    && !beside(Side {
                        left: self.pieces[hot[k - 1]].bbox,
                        right: self.pieces[at].bbox,
                        traits: self.side(likely, hot[k - 1], at),
                    })
                {
                    bands.push(self.band(std::mem::take(&mut pieces), line));
                }
                pieces.push(at);
            }
            if !pieces.is_empty() {
                bands.push(self.band(pieces, line));
            }
        }
        bands
    }

    fn band(&self, pieces: Vec<usize>, line: usize) -> Band {
        Band {
            bbox: union_all(pieces.iter().map(|&at| self.pieces[at].bbox)),
            pieces,
            line,
        }
    }

    fn side(&self, likely: &[f32], left: usize, right: usize) -> [f32; SIDE] {
        let (a, b) = (&self.pieces[left], &self.pieces[right]);
        let line = &self.lines[a.line];
        let em = line.size;
        let (from, to) = (a.bbox.right(), b.bbox.x);
        let centre = (from + to) / 2.0;
        let crossed = |line: &Line| {
            line.pieces
                .clone()
                .any(|at| self.pieces[at].bbox.x < centre && self.pieces[at].bbox.right() > centre)
        };
        let run = |lines: &mut dyn Iterator<Item = usize>| {
            let (mut length, mut free) = (0usize, to - from);
            for at in lines.take(40) {
                let mut gap = (from, to);
                for piece in &self.pieces[self.lines[at].pieces.clone()] {
                    if piece.bbox.cx() < centre {
                        gap.0 = gap.0.max(piece.bbox.right());
                    } else {
                        gap.1 = gap.1.min(piece.bbox.x);
                    }
                }
                if gap.1 - gap.0 < 0.3 * em {
                    break;
                }
                free = free.min(gap.1 - gap.0);
                length += 1;
            }
            (length as f32, free / em)
        };
        let (up, tight) = run(&mut (0..a.line).rev());
        let (down, snug) = run(&mut (a.line + 1..self.lines.len()));
        let near = a.line.saturating_sub(12)..(a.line + 13).min(self.lines.len());
        let (mut both, mut lone, mut cold, mut worded, mut starts, mut ends) = (0, 0, 0, 0, 0, 0);
        let mut chars = [0usize; 2];
        let count = near.len();
        for other in &self.lines[near] {
            let (mut sides, mut chill) = ([None::<usize>; 2], false);
            for at in other.pieces.clone() {
                let piece = &self.pieces[at];
                let side = usize::from(piece.bbox.cx() > centre);
                chars[side] += piece.tally.chars;
                chill |= likely[at] < HOT;
                if side == 0 {
                    sides[0] = Some(at);
                } else if sides[1].is_none() {
                    sides[1] = Some(at);
                }
            }
            cold += usize::from(chill);
            match sides {
                [Some(_), Some(at)] => {
                    both += 1;
                    worded += usize::from(!self.pieces[at].figure);
                    starts += usize::from((self.pieces[at].bbox.x - b.bbox.x).abs() < 0.35 * em);
                }
                [None, None] => {}
                _ => lone += 1,
            }
            ends += usize::from(
                sides[0].is_some_and(|at| (self.pieces[at].bbox.right() - from).abs() < 0.35 * em),
            );
        }
        let open = self.lines.iter().filter(|line| !crossed(line)).count();
        let split = self
            .lines
            .iter()
            .filter(|line| {
                !crossed(line)
                    && line
                        .pieces
                        .clone()
                        .any(|at| self.pieces[at].bbox.cx() < centre)
                    && line
                        .pieces
                        .clone()
                        .any(|at| self.pieces[at].bbox.cx() > centre)
            })
            .count();
        let mut gaps: Vec<f32> = self.pieces[line.pieces.clone()]
            .windows(2)
            .map(|pair| pair[1].bbox.x - pair[0].bbox.right())
            .collect();
        let middle = super::geom::median(&mut gaps).max(0.1);
        let after = line.pieces.clone().filter(|&at| at > right).count();
        [
            (to - from) / em,
            (to - from) / middle,
            line.pieces.len() as f32,
            (centre / self.width).clamp(0.0, 1.0),
            up,
            down,
            tight.min(FAR),
            snug.min(FAR),
            share(both, count),
            share(lone, count),
            share(cold, count),
            share(worded, both),
            share(starts, both),
            share(ends, count),
            share(open, self.lines.len()),
            share(split, self.lines.len()),
            flag(a.figure),
            flag(b.figure),
            likely[left],
            likely[right],
            (chars[0] as f32).min(2000.0),
            (chars[1] as f32).min(2000.0),
            a.size / b.size,
            (a.baseline - b.baseline).abs() / em,
            (left - line.pieces.start) as f32,
            after as f32,
            share(a.tally.bold, a.tally.chars),
            share(b.tally.bold, b.tally.chars),
            (a.bbox.w / em).min(FAR),
            (b.bbox.w / em).min(FAR),
        ]
    }

    fn joint(
        &self,
        page: &PageInput,
        grids: &[Grid],
        likely: &[f32],
        bands: &[Band],
        group: &Group,
        next: usize,
    ) -> [f32; JOINT] {
        let last = &bands[*group.bands.last().expect("a group holds a band")];
        let band = &bands[next];
        let em = self.lines[band.line].size;
        let mean = |band: &Band, of: &dyn Fn(usize) -> f32| {
            band.pieces.iter().map(|&at| of(at)).sum::<f32>() / band.pieces.len() as f32
        };
        let sure = |at: usize| likely[at];
        let figure = |at: usize| flag(self.pieces[at].figure);
        let bold = |at: usize| share(self.pieces[at].tally.bold, self.pieces[at].tally.chars);
        let chars = |band: &Band| -> usize {
            band.pieces
                .iter()
                .map(|&at| self.pieces[at].tally.chars)
                .sum()
        };
        let step = self.lines[band.line].baseline - self.lines[last.line].baseline;
        let mut pitches: Vec<f32> = group
            .bands
            .windows(2)
            .map(|w| self.lines[bands[w[1]].line].baseline - self.lines[bands[w[0]].line].baseline)
            .collect();
        let pitch = super::geom::median(&mut pitches);
        let span = group.bbox.union(&band.bbox);
        let ahead: Vec<&Band> = bands[next..]
            .iter()
            .filter(|b| b.bbox.overlap_x(&span) > 0.0)
            .take(4)
            .collect();
        let following = ahead.get(1).map_or(0.0, |after| {
            self.lines[after.line].baseline - self.lines[band.line].baseline
        });
        let between: Vec<usize> = (last.line + 1..band.line)
            .flat_map(|line| self.lines[line].pieces.clone())
            .filter(|&at| self.pieces[at].bbox.overlap_x(&span) > 0.0)
            .collect();
        let recent: Vec<&Rect> = group
            .bands
            .iter()
            .rev()
            .take(4)
            .flat_map(|&at| &bands[at].pieces)
            .map(|&at| &self.pieces[at].bbox)
            .collect();
        let coming: Vec<&Rect> = ahead
            .iter()
            .flat_map(|band| &band.pieces)
            .map(|&at| &self.pieces[at].bbox)
            .collect();
        let fits = |of: fn(&Rect) -> f32| {
            let near = coming
                .iter()
                .filter(|c| recent.iter().any(|r| (of(r) - of(c)).abs() < 0.35 * em))
                .count();
            share(near, coming.len())
        };
        let rules: Vec<&Rect> = page
            .rules
            .iter()
            .filter(|r| {
                r.h <= 1.5
                    && r.w >= 6.0
                    && r.overlap_x(&span) > 0.3 * band.bbox.w
                    && r.cy() > last.bbox.cy()
                    && r.cy() < band.bbox.cy()
            })
            .collect();
        let held = |bbox: &Rect| {
            grids
                .iter()
                .position(|grid| !grid.rows_only && grid.bbox.contains_center(bbox))
        };
        let (grid, own) = (held(&last.bbox), held(&band.bbox));
        let opening: Vec<&Band> = group.bands.iter().take(3).map(|&at| &bands[at]).collect();
        let wording = |at: usize| {
            self.pieces[at]
                .words
                .iter()
                .map(|&id| page.words[id as usize].text.as_str())
        };
        let echoed = |band: &Band| {
            let count = band
                .pieces
                .iter()
                .filter(|&&at| {
                    opening
                        .iter()
                        .flat_map(|first| &first.pieces)
                        .any(|&first| first != at && wording(first).eq(wording(at)))
                })
                .count();
            share(count, band.pieces.len())
        };
        let shaded = |band: &Band| {
            flag(page.fills.iter().any(|fill| {
                fill.h >= 0.6 * em
                    && fill.h <= 6.0 * em
                    && fill.overlap_x(&band.bbox) > 0.5 * band.bbox.w
                    && fill.y < band.bbox.cy()
                    && fill.bottom() > band.bbox.cy()
            }))
        };
        let average = |bands: &[&Band], of: &dyn Fn(usize) -> f32| {
            bands.iter().map(|band| mean(band, of)).sum::<f32>() / bands.len().max(1) as f32
        };
        let latest: Vec<&Band> = group
            .bands
            .iter()
            .rev()
            .take(4)
            .map(|&at| &bands[at])
            .collect();
        let start = opening[0];
        let label = |band: &Band| {
            flag((self.pieces[band.pieces[0]].bbox.x - group.bbox.x).abs() < 1.5 * em)
        };
        let upper = |at: usize| share(self.pieces[at].tally.upper, self.pieces[at].tally.letters);
        let wide = coming
            .iter()
            .map(|c| c.right())
            .fold(f32::MIN, f32::max)
            .min(self.width)
            - coming.iter().map(|c| c.x).fold(f32::MAX, f32::min).max(0.0);
        [
            ((band.bbox.y - last.bbox.bottom()) / em).min(FAR),
            (step / em).min(FAR),
            if pitch > 0.0 {
                (step / pitch).min(FAR)
            } else {
                0.0
            },
            if following > 0.0 {
                (step / following).min(FAR)
            } else {
                0.0
            },
            // Two separate bands can occupy the same baseline. Their gap is zero.
            (band.line.saturating_sub(last.line + 1) as f32).min(20.0),
            between.iter().map(|&at| likely[at]).fold(-1.0, f32::max),
            between
                .iter()
                .map(|&at| self.pieces[at].tally.chars as f32)
                .sum::<f32>()
                .min(1000.0),
            mean(last, &sure),
            mean(band, &sure),
            (last.pieces.len() as f32).min(20.0),
            (band.pieces.len() as f32).min(20.0),
            mean(last, &figure),
            mean(band, &figure),
            mean(last, &bold),
            mean(band, &bold),
            em / self.lines[last.line].size,
            ((band.bbox.x - group.bbox.x) / em).clamp(-FAR, FAR),
            ((band.bbox.right() - group.bbox.right()) / em).clamp(-FAR, FAR),
            band.bbox.w / group.bbox.w.max(1.0),
            band.bbox.overlap_x(&group.bbox) / band.bbox.w.max(1.0),
            (rules.len() as f32).min(10.0),
            rules.iter().map(|r| r.w).fold(0.0, f32::max) / span.w.max(1.0),
            (group.bands.len() as f32).min(60.0),
            group
                .bands
                .iter()
                .map(|&at| bands[at].pieces.len() as f32)
                .sum::<f32>()
                / group.bands.len() as f32,
            coming.len() as f32 / ahead.len().max(1) as f32,
            fits(|r| r.x),
            fits(Rect::right),
            fits(Rect::cx),
            wide / group.bbox.w.max(1.0),
            (chars(last) as f32).min(300.0),
            (chars(band) as f32).min(300.0),
            flag(grid.is_some() && grid == own),
            flag(grid.is_some()) + flag(own.is_some()),
            band.bbox.cy() / self.height,
            ahead.iter().map(|b| mean(b, &figure)).sum::<f32>() / ahead.len().max(1) as f32,
            (ahead.len() as f32).min(4.0),
            echoed(band),
            ahead.get(1).map_or(0.0, |after| echoed(after)),
            shaded(band),
            shaded(last),
            shaded(start),
            average(&latest, &figure),
            average(&opening, &figure),
            average(&latest, &bold),
            mean(start, &bold),
            em / self.lines[start.line].size,
            label(band) - label(last),
            mean(band, &upper) - mean(last, &upper),
        ]
    }

    pub fn likely(&self, first: &[[f32; FIRST]]) -> Vec<f32> {
        let hints: Vec<f32> = first.iter().map(super::judge::cell).collect();
        if hints.iter().all(|hint| *hint < 0.05) {
            return hints;
        }
        self.second(first, &hints)
            .iter()
            .map(super::judge::tabular)
            .collect()
    }

    pub(crate) fn judged(
        &self,
        page: &PageInput,
        grids: &[Grid],
        captions: &[(Rect, bool)],
    ) -> (Vec<f32>, Vec<Field>) {
        let likely = self.likely(&self.first(page, grids, captions));
        let fields = self.fields(
            page,
            grids,
            &likely,
            |side| super::judge::side(&side.traits) > 0.5,
            |joint| super::judge::joint(&joint.traits) > 0.5,
        );
        let fields = fields
            .into_iter()
            .filter_map(|field| self.uncaptioned(field, captions))
            .collect();
        (likely, fields)
    }

    /// A numbered caption on the first lines of a field stands above the table.
    /// Its words can have wide gaps between them when the line is justified.
    fn uncaptioned(&self, mut field: Field, captions: &[(Rect, bool)]) -> Option<Field> {
        let line = field.pieces.iter().map(|&at| self.pieces[at].line).min()?;
        let em = self.lines[line].size.max(1.0);
        let on = |line: usize| {
            let mut row: Vec<usize> = field.pieces.clone();
            row.retain(|&at| self.pieces[at].line == line);
            row.sort_by(|&a, &b| self.pieces[a].bbox.x.total_cmp(&self.pieces[b].bbox.x));
            row
        };
        let first = on(line);
        let labelled = |at: usize| {
            let piece = &self.pieces[at].bbox;
            captions
                .iter()
                .any(|(label, _)| piece.contains_center(label) && label.x - piece.x < 0.5 * em)
        };
        let mut caption = Vec::new();
        let (ink, below) = if let Some(opens) = first.iter().position(|&at| labelled(at)) {
            caption.push(first[opens]);
            for &next in &first[opens + 1..] {
                let last = &self.pieces[caption[caption.len() - 1]].bbox;
                if self.pieces[next].bbox.x - last.right() > 4.0 * em {
                    break;
                }
                caption.push(next);
            }
            let lines = field.pieces.iter().map(|&at| self.pieces[at].line);
            let next = lines.filter(|&at| at > line).min();
            (
                union_all(caption.iter().map(|&at| self.pieces[at].bbox)),
                next.map(&on).unwrap_or_default(),
            )
        } else {
            // The caption itself is above the field, and its end is in it.
            let top = self.pieces[*first.first()?].bbox.y;
            let above = (0..self.pieces.len()).find(|&at| {
                let bottom = self.pieces[at].bbox.bottom();
                bottom <= top && top - bottom < 0.8 * em && labelled(at)
            });
            let Some(above) = above else {
                return Some(field);
            };
            (self.pieces[above].bbox, first)
        };
        // A caption that fills its line runs on in the next one.
        if ink.w >= 0.85 * field.bbox.w
            && let [only] = below[..]
        {
            let text = &self.pieces[only].bbox;
            let near = text.y - ink.bottom() < 0.8 * em;
            let level = (text.x - ink.x).abs() < 0.5 * em;
            let centred = (text.cx() - ink.cx()).abs() < 0.5 * em;
            let size = self.lines[self.pieces[only].line].size;
            if near && (level || centred) && (size - em).abs() < 0.1 * em {
                caption.push(only);
            }
        }
        field.pieces.retain(|at| !caption.contains(at));
        if field.pieces.is_empty() {
            return None;
        }
        field.bbox = union_all(field.pieces.iter().map(|&at| self.pieces[at].bbox));
        field.words = field
            .pieces
            .iter()
            .map(|&at| self.pieces[at].words.len())
            .sum();
        Some(field)
    }

    fn gather(&self, groups: &[Group], held: &mut [Vec<usize>]) {
        let mut taken = vec![false; self.pieces.len()];
        held.iter().flatten().for_each(|&at| taken[at] = true);
        for (at, piece) in self.pieces.iter().enumerate().filter(|(at, _)| !taken[*at]) {
            let inside = |group: &Group| {
                let (x, y) = (piece.bbox.cx(), piece.bbox.cy());
                x >= group.bbox.x
                    && x <= group.bbox.right()
                    && y >= group.bbox.y
                    && y <= group.bbox.bottom()
            };
            let homes: Vec<usize> = (0..groups.len()).filter(|&g| inside(&groups[g])).collect();
            if let [home] = homes[..] {
                held[home].push(at);
                held[home].sort_unstable();
            }
        }
    }

    fn reunite(
        &self,
        page: &PageInput,
        grids: &[Grid],
        likely: &[f32],
        bands: &[Band],
        mut groups: Vec<Group>,
        same: &mut impl FnMut(Joint) -> bool,
    ) -> Vec<Group> {
        groups.sort_by(|a, b| a.bbox.y.total_cmp(&b.bbox.y));
        let mut at = 0;
        while at < groups.len() {
            let above = &groups[at];
            let below = (at + 1..groups.len()).find(|&other| {
                groups[other].bbox.overlap_x(&above.bbox) > 0.0
                    && groups[other].bbox.y > above.bbox.cy()
            });
            if let Some(other) = below {
                let next = groups[other].bands[0];
                let last = &bands[*above.bands.last().expect("a group holds a band")];
                let apart = bands[next].bbox.overlap_x(&above.bbox) <= 0.0;
                if apart
                    && bands[next].line > last.line
                    && same(Joint {
                        above: last.bbox,
                        below: bands[next].bbox,
                        traits: self.joint(page, grids, likely, bands, above, next),
                    })
                {
                    let mut lower = groups.remove(other);
                    let upper = &mut groups[at];
                    upper.bbox = upper.bbox.union(&lower.bbox);
                    upper.bands.append(&mut lower.bands);
                    upper.bands.sort_unstable();
                    continue;
                }
            }
            at += 1;
        }
        groups
    }

    pub(crate) fn fields(
        &self,
        page: &PageInput,
        grids: &[Grid],
        likely: &[f32],
        beside: impl FnMut(Side) -> bool,
        mut same: impl FnMut(Joint) -> bool,
    ) -> Vec<Field> {
        let bands = self.bands(likely, beside);
        let mut groups: Vec<Group> = Vec::new();
        for (next, band) in bands.iter().enumerate() {
            let home = groups
                .iter()
                .enumerate()
                .filter(|(_, group)| group.bbox.overlap_x(&band.bbox) > 0.0)
                .max_by(|a, b| a.1.bbox.bottom().total_cmp(&b.1.bbox.bottom()))
                .map(|(at, _)| at);
            if let Some(at) = home {
                let group = &groups[at];
                let last = &bands[*group.bands.last().expect("a group holds a band")];
                let traits = self.joint(page, grids, likely, &bands, group, next);
                if same(Joint {
                    above: last.bbox,
                    below: band.bbox,
                    traits,
                }) {
                    let group = &mut groups[at];
                    group.bbox = group.bbox.union(&band.bbox);
                    group.bands.push(next);
                    continue;
                }
            }
            groups.push(Group {
                bands: vec![next],
                bbox: band.bbox,
            });
        }
        let size = |at: usize| self.lines[bands[at].line].size;
        let raised = |line: &Group, field: &Group| {
            field.bands.iter().any(|&at| {
                size(line.bands[0]) <= 0.85 * size(at)
                    && line.bbox.overlap_y(&bands[at].bbox) >= 0.5 * line.bbox.h
            })
        };
        let groups = self.reunite(page, grids, likely, &bands, groups, &mut same);
        let groups = absorbed(groups, raised);
        let mut held: Vec<Vec<usize>> = groups
            .iter()
            .map(|group| {
                group
                    .bands
                    .iter()
                    .flat_map(|&at| bands[at].pieces.iter().copied())
                    .collect()
            })
            .collect();
        self.gather(&groups, &mut held);
        groups
            .into_iter()
            .zip(held)
            .map(|(group, pieces)| Field {
                bbox: group.bbox,
                words: pieces.iter().map(|&at| self.pieces[at].words.len()).sum(),
                likely: pieces.iter().map(|&at| likely[at]).sum::<f32>() / pieces.len() as f32,
                pieces,
            })
            .collect()
    }
}
