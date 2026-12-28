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

pub struct Found {
    bar: Rect,
    beside: usize,
}

struct Page<'a> {
    gray: &'a GrayImage,
    across: f32,
    down: f32,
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
                found.push(Found { bar, beside: at });
            }
        }
    }
    found
}

pub fn write(found: Vec<Found>, words: &mut Vec<Word>) {
    for Found { bar, beside } in found {
        let near = &words[beside];
        let mark = Word {
            text: BAR.to_owned(),
            bbox: Rect::new(bar.x, near.bbox.y, bar.w, near.bbox.h),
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
    }
}
