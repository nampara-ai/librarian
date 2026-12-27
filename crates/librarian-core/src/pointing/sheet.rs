//! The words of a page as lines and segments. A segment is a run of words with
//! no wide gap and no drawn line between them.
use crate::layout::{Document, PageInput, Rect};
use std::{collections::BTreeMap, ops::Range};

pub struct Word {
    pub text: String,
    /// Index in the page's word list.
    pub index: u32,
    pub bbox: Rect,
    pub size: f32,
    pub bold: bool,
    pub segment: usize,
    pub tokens: Vec<u32>,
    pub colon: bool,
}

pub struct Segment {
    pub words: Range<usize>,
    pub bbox: Rect,
    pub line: usize,
    pub size: f32,
}

pub struct Sheet {
    pub number: u32,
    pub words: Vec<Word>,
    pub segments: Vec<Segment>,
    /// Segments of every line, from left to right.
    pub lines: Vec<Range<usize>>,
    /// Nearest heading above, for every segment.
    pub heading: Vec<Option<u32>>,
    pub headings: Vec<Vec<u32>>,
}

/// Every distinct token once, so that likenesses are computed once.
#[derive(Default)]
pub struct Vocabulary {
    ids: BTreeMap<String, u32>,
    pub names: Vec<String>,
}

impl Vocabulary {
    pub fn id(&mut self, token: String) -> u32 {
        let next = self.names.len() as u32;
        *self.ids.entry(token).or_insert_with_key(|t| {
            self.names.push(t.clone());
            next
        })
    }
}

pub fn right(r: &Rect) -> f32 {
    r.x + r.w
}

pub fn bottom(r: &Rect) -> f32 {
    r.y + r.h
}

pub fn union(a: Rect, b: &Rect) -> Rect {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect {
        x,
        y,
        w: right(&a).max(right(b)) - x,
        h: bottom(&a).max(bottom(b)) - y,
    }
}

pub fn read(
    page: &PageInput,
    document: &Document,
    bold: impl Fn(u32) -> bool,
    vocabulary: &mut Vocabulary,
) -> Sheet {
    let mut order: Vec<usize> = (0..page.words.len())
        .filter(|&i| {
            let w = &page.words[i];
            w.excluded.is_none() && !w.rotated && !w.text.trim().is_empty() && w.bbox.finite()
        })
        .collect();
    let middle = |i: usize| page.words[i].bbox.y + page.words[i].bbox.h / 2.;
    order.sort_by(|&a, &b| middle(a).total_cmp(&middle(b)));
    // Lines: a word joins the current line while its middle lies within it.
    let mut lines: Vec<Vec<usize>> = Vec::new();
    let mut centre = f32::MIN;
    for i in order {
        let w = &page.words[i];
        let tall = w.size.max(w.bbox.h).max(4.);
        if (middle(i) - centre).abs() <= tall * 0.4
            && let Some(line) = lines.last_mut()
        {
            line.push(i);
            centre += (middle(i) - centre) / line.len() as f32;
        } else {
            lines.push(vec![i]);
            centre = middle(i);
        }
    }
    let upright: Vec<&Rect> = page
        .rules
        .iter()
        .filter(|r| r.w <= 1.5 && r.h > 4.)
        .collect();
    let mut sheet = Sheet {
        number: page.number,
        words: vec![],
        segments: vec![],
        lines: vec![],
        heading: vec![],
        headings: vec![],
    };
    for (l, mut line) in lines.into_iter().enumerate() {
        line.sort_by(|&a, &b| page.words[a].bbox.x.total_cmp(&page.words[b].bbox.x));
        let first = sheet.segments.len();
        let mut last: Option<usize> = None;
        for i in line {
            let w = &page.words[i];
            let apart = last.is_none_or(|p| {
                let before = &page.words[p].bbox;
                let gap = w.bbox.x - right(before);
                let size = w.size.max(page.words[p].size).max(4.);
                gap > size * 0.95
                    || (gap > size * 0.05
                        && upright.iter().any(|r| {
                            r.x >= right(before) - 1.
                                && r.x <= w.bbox.x + 1.
                                && r.y < bottom(&w.bbox) - 1.
                                && bottom(r) > w.bbox.y + 1.
                        }))
            });
            let at = sheet.words.len();
            if apart {
                sheet.segments.push(Segment {
                    words: at..at,
                    bbox: w.bbox,
                    line: l,
                    size: w.size,
                });
            }
            let id = sheet.segments.len() - 1;
            let segment = &mut sheet.segments[id];
            segment.words.end = at + 1;
            segment.bbox = union(segment.bbox, &w.bbox);
            sheet.words.push(Word {
                text: w.text.clone(),
                index: i as u32,
                bbox: w.bbox,
                size: w.size,
                bold: bold(w.ink_font.unwrap_or(w.font)),
                segment: id,
                tokens: super::text::tokens(&w.text)
                    .into_iter()
                    .map(|t| vocabulary.id(t))
                    .collect(),
                colon: w.text.ends_with([':', '：']),
            });
            last = Some(i);
        }
        sheet.lines.push(first..sheet.segments.len());
    }
    let mut heads: Vec<(f32, u32)> = Vec::new();
    for e in document.elements.iter().filter(|e| e.page == page.number) {
        if matches!(
            e.role,
            crate::layout::Role::Heading | crate::layout::Role::Title
        ) {
            heads.push((e.bbox.y, sheet.headings.len() as u32));
            sheet.headings.push(
                super::text::tokens(&e.text)
                    .into_iter()
                    .map(|t| vocabulary.id(t))
                    .collect(),
            );
        }
    }
    heads.sort_by(|a, b| a.0.total_cmp(&b.0));
    sheet.heading = sheet
        .segments
        .iter()
        .map(|s| {
            heads
                .iter()
                .rev()
                .find(|h| h.0 < s.bbox.y - 1.)
                .map(|h| h.1)
        })
        .collect();
    sheet
}
