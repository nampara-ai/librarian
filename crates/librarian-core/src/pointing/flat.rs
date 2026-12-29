//! Documents without positions, such as Word files, workbooks and mail. Their
//! elements are set out on pages of our own, lines below one another and the
//! columns of a table side by side, so that the same reading serves them. The
//! positions mean nothing outside: a report names the element and the cell.
use super::Report;
use crate::layout::{Document, Element, PageInput, Rect, Word};
use std::collections::BTreeMap;

const SIZE: f32 = 10.;
const LETTER: f32 = 0.5 * SIZE;
const SPACE: f32 = 0.28 * SIZE;
const LINE: f32 = 1.3 * SIZE;

/// Element, and row and column in a table.
type Place = (String, Option<[u32; 2]>);

/// For every page and word of ours, where it stands in the document.
#[derive(Default)]
pub struct Places(BTreeMap<(u32, u32), Place>);

fn width(text: &str) -> f32 {
    let words = text.split_whitespace();
    let letters: usize = words.clone().map(|w| w.chars().count()).sum();
    letters as f32 * LETTER + words.count().saturating_sub(1) as f32 * SPACE
}

struct Setter {
    page: PageInput,
    y: f32,
    places: Places,
}

impl Setter {
    fn line(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        bold: bool,
        size: f32,
        place: &Place,
    ) -> Vec<u32> {
        let (mut x, mut out) = (x, Vec::new());
        let scale = size / SIZE;
        for word in text.split_whitespace() {
            let w = word.chars().count() as f32 * LETTER * scale;
            let index = self.page.words.len() as u32;
            self.page.words.push(Word {
                text: word.to_owned(),
                bbox: Rect { x, y, w, h: size },
                font: u32::from(bold),
                size,
                line: y as u32,
                baseline: y + 0.8 * size,
                confidence: 1.,
                ..Word::default()
            });
            self.places
                .0
                .insert((self.page.number, index), place.clone());
            out.push(index);
            x += w + SPACE * scale;
        }
        self.page.width = self.page.width.max(x);
        out
    }

    fn table(&mut self, e: &mut Element) {
        let mut widths = vec![2. * SIZE; e.cols as usize];
        for c in e.cells.iter().filter(|c| c.colspan <= 1) {
            if let Some(w) = widths.get_mut(c.col as usize) {
                *w = c.text.lines().map(width).fold(*w, f32::max);
            }
        }
        let mut left = vec![0.; widths.len() + 1];
        for (i, w) in widths.iter().enumerate() {
            left[i + 1] = left[i] + w + 2. * SIZE;
        }
        let mut heights = vec![1_usize; e.rows as usize];
        for c in e.cells.iter().filter(|c| c.rowspan <= 1) {
            if let Some(h) = heights.get_mut(c.row as usize) {
                *h = (*h).max(c.text.lines().count());
            }
        }
        let mut top = vec![self.y; heights.len() + 1];
        for (i, h) in heights.iter().enumerate() {
            top[i + 1] = top[i] + *h as f32 * LINE + 0.4 * SIZE;
        }
        let edge = |all: &[f32], i: u32| all[(i as usize).min(all.len() - 1)];
        for c in &mut e.cells {
            let (x, y) = (edge(&left, c.col), edge(&top, c.row));
            c.bbox = Rect {
                x,
                y,
                w: edge(&left, c.col + c.colspan.max(1)) - x,
                h: edge(&top, c.row + c.rowspan.max(1)) - y,
            };
            let place = (e.id.clone(), Some([c.row, c.col]));
            c.words = c
                .text
                .lines()
                .enumerate()
                .flat_map(|(i, l)| self.line(l, x, y + i as f32 * LINE, c.header, SIZE, &place))
                .collect();
        }
        e.bbox = Rect {
            x: 0.,
            y: self.y,
            w: edge(&left, e.cols),
            h: edge(&top, e.rows) - self.y,
        };
        self.y = edge(&top, e.rows) + SIZE;
    }

    fn text(&mut self, e: &mut Element) {
        let size = if e.font_size > 4. { e.font_size } else { SIZE };
        let (top, place) = (self.y, (e.id.clone(), None));
        for line in e.text.lines() {
            // A tab in a line is a column.
            let mut x = 0.;
            for part in line.split('\t') {
                e.words
                    .extend(self.line(part, x, self.y, e.bold, size, &place));
                let end = x + width(part) * size / SIZE + 2. * size;
                x = (end / 72.).ceil() * 72.;
            }
            self.y += 1.3 * size;
        }
        e.bbox = Rect {
            x: 0.,
            y: top,
            w: self.page.width,
            h: self.y - top,
        };
        self.y += 0.5 * size;
    }
}

/// Give the elements of a document positions, and return the pages they stand on.
pub fn set(document: &mut Document) -> (Vec<PageInput>, Places) {
    let mut numbers: Vec<u32> = document.elements.iter().map(|e| e.page).collect();
    numbers.sort_unstable();
    numbers.dedup();
    let (mut pages, mut places) = (Vec::new(), Places::default());
    for number in numbers {
        let mut setter = Setter {
            page: PageInput {
                number,
                width: 400.,
                ..PageInput::default()
            },
            y: SIZE,
            places,
        };
        for e in document.elements.iter_mut().filter(|e| e.page == number) {
            if e.cells.is_empty() {
                setter.text(e);
            } else {
                setter.table(e);
            }
        }
        setter.page.height = setter.y + SIZE;
        pages.push(setter.page);
        places = setter.places;
    }
    (pages, places)
}

/// Name the element and the cell of every value in place of our own positions.
pub fn name(report: &mut Report, places: &Places) {
    for found in &mut report.fields {
        found.bbox = None;
        let words = std::mem::take(&mut found.words);
        let first = found.page.zip(words.first().copied());
        if let Some((element, cell)) = first.and_then(|at| places.0.get(&at)) {
            found.element = Some(element.clone());
            found.cell = *cell;
        }
    }
}
