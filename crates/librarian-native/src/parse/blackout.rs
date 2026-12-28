use image::GrayImage;
use librarian_core::layout::{BAR, Exclusion, Marks, Rect, Word};
use std::ops::Range;

const DARK: u8 = 72;
const LIGHT: u8 = 128;
const SOLID: f32 = 0.95;
const NEAR: f32 = 1.5;
const LONG: f32 = 1.2;
const LOW: f32 = 0.6;
const HIGH: f32 = 2.2;
const LEAST: usize = 24;
const MARGIN: f32 = 1.5;
const OUTSIDE: f32 = 0.4;
const WHOLE: f32 = 0.93;
const SMALL: f32 = 4.0;
/// A stroke of a marker pen, in squares of this share of the size of the type.
const SQUARE: f32 = 0.16;
const INKED: f32 = 0.85;
/// The least block of squares that no letter fills.
const BLOCK: (usize, usize) = (6, 3);
const FILLED: f32 = 0.6;
const STROKE: f32 = 1.5;
/// How far the ink of a bar may run on, as into a letter beside it.
const APART: f32 = 1.5;

pub struct Found {
    bar: Rect,
    /// The word that lends the mark its type.
    beside: usize,
    /// The mark stands in no line of the words read.
    alone: bool,
}

struct Page<'a> {
    gray: &'a GrayImage,
    across: f32,
    down: f32,
}

/// The page in squares, each full of ink or not. A letter or a thin rule fills
/// few of them.
struct Squares {
    side: f32,
    columns: usize,
    rows: usize,
    inked: Vec<bool>,
}

impl Squares {
    /// Whether the ink of the bar ends with it. A dark edge or corner of a
    /// photograph goes on into the rest of the picture.
    fn apart(&self, bar: &Rect, size: f32) -> bool {
        let at = |value: f32, limit: usize| ((value / self.side) as usize).min(limit);
        let room = bar.grow(APART * size);
        let (left, right) = (at(bar.x, self.columns), at(bar.right(), self.columns));
        let (top, bottom) = (at(bar.y, self.rows), at(bar.bottom(), self.rows));
        let mut seen = vec![false; self.inked.len()];
        let mut open: Vec<usize> = (top..bottom)
            .flat_map(|y| (left..right).map(move |x| y * self.columns + x))
            .collect();
        while let Some(square) = open.pop() {
            if !self.inked[square] || std::mem::replace(&mut seen[square], true) {
                continue;
            }
            let (x, y) = (square % self.columns, square / self.columns);
            if !room.contains_point((x as f32 + 0.5) * self.side, (y as f32 + 0.5) * self.side) {
                return false;
            }
            for y in y.saturating_sub(1)..(y + 2).min(self.rows) {
                open.extend(
                    (x.saturating_sub(1)..(x + 2).min(self.columns)).map(|x| y * self.columns + x),
                );
            }
        }
        true
    }
}

impl Page<'_> {
    fn columns(&self, from: f32, to: f32) -> Range<u32> {
        let limit = self.gray.width();
        let at = |x: f32| ((x * self.across).round().max(0.0) as u32).min(limit);
        at(from)..at(to)
    }

    fn rows(&self, from: f32, to: f32) -> Range<u32> {
        let limit = self.gray.height();
        let at = |y: f32| ((y * self.down).round().max(0.0) as u32).min(limit);
        at(from)..at(to)
    }

    fn share(&self, columns: Range<u32>, rows: Range<u32>, wanted: impl Fn(u8) -> bool) -> f32 {
        let total = columns.len() * rows.len();
        let count = rows
            .flat_map(|y| columns.clone().map(move |x| (x, y)))
            .filter(|&(x, y)| wanted(self.gray.get_pixel(x, y)[0]))
            .count();
        if total == 0 {
            0.0
        } else {
            count as f32 / total as f32
        }
    }

    fn dark(&self, columns: Range<u32>, rows: Range<u32>) -> f32 {
        self.share(columns, rows, |value| value <= DARK)
    }

    fn bar(&self, word: &Word, rightward: bool) -> Option<Rect> {
        let (size, middle) = (word.size, word.bbox.cy());
        let band = self.rows(middle - 0.25 * size, middle + 0.25 * size);
        let solid = |x: u32| self.dark(x..x + 1, band.clone()) >= SOLID;
        let reach = (NEAR * size * self.across) as u32;
        let (start, end) = if rightward {
            let edge = self.columns(word.bbox.right(), word.bbox.right()).start;
            let limit = self.gray.width();
            let start = (edge..(edge + reach).min(limit)).find(|x| solid(*x))?;
            let end = (start..limit).find(|x| !solid(*x)).unwrap_or(limit);
            (start, end)
        } else {
            let edge = self.columns(word.bbox.x, word.bbox.x).start;
            let last = (edge.saturating_sub(reach)..edge)
                .rev()
                .find(|x| solid(*x))?;
            let start = (0..last).rev().find(|x| !solid(*x)).map_or(0, |x| x + 1);
            (start, last + 1)
        };
        let inner = start + (end - start) / 4..end - (end - start) / 4;
        let centre = (band.start + band.end) / 2;
        let filled = |y: u32| self.dark(inner.clone(), y..y + 1) >= SOLID;
        let top = (0..centre).rev().find(|y| !filled(*y)).map_or(0, |y| y + 1);
        let floor = self.gray.height();
        let bottom = (centre..floor).find(|y| !filled(*y)).unwrap_or(floor);
        let bar = Rect::from_edges(
            start as f32 / self.across,
            top as f32 / self.down,
            end as f32 / self.across,
            bottom as f32 / self.down,
        );
        let slip = |scale: f32| (0.15 * size * scale).ceil() as u32;
        let (aside, above) = (slip(self.across), slip(self.down));
        let (right, floor) = (self.gray.width(), self.gray.height());
        let beyond = |low: u32, high: u32, slip: u32, limit: u32| {
            [
                low.saturating_sub(2 * slip)..low.saturating_sub(slip),
                (high + slip).min(limit)..(high + 2 * slip).min(limit),
            ]
        };
        let paper = |columns: Range<u32>, rows: Range<u32>| self.dark(columns, rows) <= OUTSIDE;
        let free = beyond(start, end, aside, right)
            .into_iter()
            .all(|columns| paper(columns, top..bottom))
            && beyond(top, bottom, above, floor)
                .into_iter()
                .all(|rows| paper(start..end, rows));
        let shaped = bar.w >= LONG * bar.h.max(size)
            && bar.h >= SMALL
            && (LOW..=HIGH).contains(&(bar.h / size))
            && self.dark(start..end, top..bottom) >= WHOLE;
        (free && shaped).then_some(bar)
    }

    fn squares(&self, size: f32) -> Option<Squares> {
        let side = SQUARE * size;
        if side * self.across.min(self.down) < 1.0 {
            return None;
        }
        let columns = (self.gray.width() as f32 / self.across / side) as usize;
        let rows = (self.gray.height() as f32 / self.down / side) as usize;
        let inked = (0..rows * columns)
            .map(|at| {
                let (x, y) = ((at % columns) as f32 * side, (at / columns) as f32 * side);
                self.dark(self.columns(x, x + side), self.rows(y, y + side)) >= INKED
            })
            .collect();
        Some(Squares {
            side,
            columns,
            rows,
            inked,
        })
    }

    /// The places that a marker pen has blackened. Their edges are ragged, so
    /// that they fill no rectangle. No letter has ink as wide and high as this.
    fn strokes(&self, squares: &Squares, size: f32) -> Vec<Rect> {
        let Squares {
            side,
            columns,
            rows,
            ref inked,
        } = *squares;
        let (across, down) = BLOCK;
        let mut solid = vec![false; inked.len()];
        for y in 0..rows.saturating_sub(down - 1) {
            for x in 0..columns.saturating_sub(across - 1) {
                let block =
                    || (y..y + down).flat_map(|y| (x..x + across).map(move |x| y * columns + x));
                if block().all(|at| inked[at]) {
                    block().for_each(|at| solid[at] = true);
                }
            }
        }
        let mut found = Vec::new();
        for start in 0..solid.len() {
            if !std::mem::take(&mut solid[start]) {
                continue;
            }
            let (mut open, mut count) = (vec![start], 0);
            let (mut left, mut right, mut top, mut bottom) = (columns, 0, rows, 0);
            while let Some(at) = open.pop() {
                let (x, y) = (at % columns, at / columns);
                count += 1;
                (left, right) = (left.min(x), right.max(x + 1));
                (top, bottom) = (top.min(y), bottom.max(y + 1));
                for y in y.saturating_sub(1)..(y + 2).min(rows) {
                    for x in x.saturating_sub(1)..(x + 2).min(columns) {
                        if std::mem::take(&mut solid[y * columns + x]) {
                            open.push(y * columns + x);
                        }
                    }
                }
            }
            let bar = Rect::from_edges(
                left as f32 * side,
                top as f32 * side,
                right as f32 * side,
                bottom as f32 * side,
            );
            let within = left > 1 && top > 1 && right + 1 < columns && bottom + 1 < rows;
            let filled = count as f32 >= FILLED * ((right - left) * (bottom - top)) as f32;
            let above = self.rows(bar.y - 0.6 * size, bar.y - 0.3 * size);
            let below = self.rows(bar.bottom() + 0.3 * size, bar.bottom() + 0.6 * size);
            let along = self.columns(bar.x, bar.right());
            let free = [above, below]
                .into_iter()
                .all(|rows| self.dark(along.clone(), rows) <= OUTSIDE);
            if within
                && filled
                && free
                && bar.w >= STROKE * bar.h.max(size)
                && (LOW..=HIGH).contains(&(bar.h / size))
            {
                found.push(bar);
            }
        }
        found
    }

    /// Adds the strokes of a pen that stand beside a word. If the page has one,
    /// those that stand alone between its margins are marked as well: such a
    /// line is black from end to end.
    fn pen(&self, squares: &Squares, size: f32, words: &mut [Word], found: &mut Vec<Found>) {
        let plain = |word: &Word| {
            word.excluded.is_none() && !word.rotated && word.size > 0.0 && word.bbox.finite()
        };
        let known = |bar: &Rect, found: &[Found]| {
            let shared = |other: &Found| bar.intersection_area(&other.bar);
            found.iter().any(|other| shared(other) >= 0.3 * bar.area())
        };
        let mut left = Vec::new();
        for bar in self.strokes(squares, size) {
            if known(&bar, found) || !squares.apart(&bar, size) {
                continue;
            }
            let inside = |word: &Word| bar.intersection_area(&word.bbox) >= 0.5 * word.bbox.area();
            let black = |word: &Word| {
                let columns = self.columns(word.bbox.x, word.bbox.right());
                self.dark(columns, self.rows(word.bbox.y, word.bbox.bottom())) >= WHOLE
            };
            for word in words.iter_mut().filter(|word| plain(word) && inside(word)) {
                if black(word) {
                    word.excluded = Some(Exclusion::Covered);
                }
            }
            // White letters on black are printed.
            if words.iter().any(|word| plain(word) && inside(word)) {
                continue;
            }
            let gap = |word: &Word| (word.bbox.x - bar.right()).max(bar.x - word.bbox.right());
            let near = words
                .iter()
                .enumerate()
                .filter(|(_, word)| {
                    plain(word)
                        && bar.overlap_y(&word.bbox) >= 0.5 * word.bbox.h
                        && gap(word) <= NEAR * word.size
                        && word.text.chars().any(char::is_alphanumeric)
                })
                .min_by(|a, b| gap(a.1).total_cmp(&gap(b.1)));
            match near {
                Some((beside, _)) => found.push(Found {
                    bar,
                    beside,
                    alone: false,
                }),
                None => left.push(bar),
            }
        }
        if found.is_empty() {
            return;
        }
        let text = words
            .iter()
            .filter(|word| plain(word))
            .map(|word| word.bbox)
            .chain(found.iter().map(|other| other.bar));
        let Some(text) = text.reduce(|a, b| a.union(&b)) else {
            return;
        };
        let text = text.grow(3.0 * size);
        for bar in left.into_iter().filter(|bar| text.contains_center(bar)) {
            let far = |word: &Word| (word.bbox.cy() - bar.cy()).abs();
            let near = words.iter().enumerate().filter(|(_, word)| plain(word));
            if let Some((beside, _)) = near.min_by(|a, b| far(a.1).total_cmp(&far(b.1))) {
                found.push(Found {
                    bar,
                    beside,
                    alone: true,
                });
            }
        }
    }
}

pub fn find(gray: &GrayImage, width: f32, height: f32, words: &mut [Word]) -> Vec<Found> {
    if width <= 0.0 || height <= 0.0 {
        return Vec::new();
    }
    let page = Page {
        gray,
        across: gray.width() as f32 / width,
        down: gray.height() as f32 / height,
    };
    let plain = |word: &Word| {
        word.excluded.is_none() && !word.rotated && word.size > 0.0 && word.bbox.finite()
    };
    for word in words.iter_mut().filter(|word| plain(word)) {
        let around = word.bbox.grow((0.15 * word.bbox.h).max(MARGIN));
        let columns = page.columns(around.x, around.right());
        let rows = page.rows(around.y, around.bottom());
        if columns.len() * rows.len() >= LEAST && page.dark(columns, rows) >= SOLID {
            word.excluded = Some(Exclusion::Covered);
        }
    }
    let mut found: Vec<Found> = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let lettered = word.text.chars().any(char::is_alphanumeric);
        let light = || {
            let columns = page.columns(word.bbox.x, word.bbox.right());
            let rows = page.rows(word.bbox.y, word.bbox.bottom());
            page.share(columns, rows, |value| value >= LIGHT) >= 0.4
        };
        if !plain(word) || !lettered || !light() {
            continue;
        }
        for rightward in [true, false] {
            let Some(bar) = page.bar(word, rightward) else {
                continue;
            };
            let taken = words
                .iter()
                .filter(|other| other.excluded.is_none())
                .any(|other| bar.intersection_area(&other.bbox) >= 0.5 * other.bbox.area());
            let known = found
                .iter()
                .any(|other| bar.intersection_area(&other.bar) >= 0.5 * bar.area());
            if !taken && !known {
                found.push(Found {
                    bar,
                    beside: at,
                    alone: false,
                });
            }
        }
    }
    let mut sizes: Vec<f32> = words.iter().filter(|w| plain(w)).map(|w| w.size).collect();
    sizes.sort_by(f32::total_cmp);
    if let Some(&size) = sizes.get(sizes.len() / 2)
        && let Some(squares) = page.squares(size)
    {
        found.retain(|other| squares.apart(&other.bar, size));
        page.pen(&squares, size, words, &mut found);
    }
    found
}

pub fn write(found: Vec<Found>, words: &mut Vec<Word>) {
    for Found { bar, beside, alone } in found {
        let near = &words[beside];
        let (bbox, line, baseline) = if alone {
            let last = words.iter().map(|word| word.line).max().unwrap_or(0);
            (bar, last + 1, 0.0)
        } else {
            let bbox = Rect::new(bar.x, near.bbox.y, bar.w, near.bbox.h);
            (bbox, near.line, near.baseline)
        };
        let mark = Word {
            text: BAR.to_owned(),
            bbox,
            line,
            baseline,
            hyphen: false,
            superscript_start: None,
            scripts: Vec::new(),
            marks: Marks::default(),
            ..near.clone()
        };
        words.push(mark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    fn sheet(blocks: &[[u32; 4]]) -> GrayImage {
        GrayImage::from_fn(600, 200, |x, y| {
            let inside = |[left, top, w, h]: &[u32; 4]| {
                (*left..left + w).contains(&x) && (*top..top + h).contains(&y)
            };
            Luma([if blocks.iter().any(inside) { 0 } else { 255 }])
        })
    }

    fn word(text: &str, x: f32, w: f32) -> Word {
        Word {
            text: text.to_owned(),
            bbox: Rect::new(x, 50.0, w, 10.0),
            size: 12.0,
            ..Word::default()
        }
    }

    #[test]
    fn a_clean_bar_in_a_line_is_marked_and_a_panel_or_stroke_is_not() {
        let marks = |blocks: &[[u32; 4]]| {
            let mut words = vec![word("is", 20.0, 20.0), word("John", 60.0, 30.0)];
            let found = find(&sheet(blocks), 300.0, 100.0, &mut words);
            let hidden = words[1].excluded.is_some();
            write(found, &mut words);
            (words.len() - 2, hidden)
        };
        assert_eq!(marks(&[[100, 94, 200, 32]]), (1, true));
        assert_eq!(marks(&[[100, 0, 200, 200]]), (0, true));
        assert_eq!(marks(&[[100, 108, 200, 4]]), (0, false));
        assert_eq!(marks(&[]), (0, false));
        // A pen leaves ragged ends, and covers a line of its own.
        let pen = [[100, 96, 190, 24], [104, 92, 90, 34], [260, 100, 60, 22]];
        assert_eq!(marks(&pen), (1, true));
        let below = [[60, 150, 200, 24], [80, 146, 100, 32]];
        assert_eq!(marks(&[&pen[..], &below[..]].concat()), (2, true));
        assert_eq!(marks(&below), (0, false));
        // The dark edge of a photograph runs on into the picture.
        let edge = [[100, 94, 200, 32], [270, 60, 100, 140]];
        assert_eq!(marks(&edge), (0, true));
    }
}
