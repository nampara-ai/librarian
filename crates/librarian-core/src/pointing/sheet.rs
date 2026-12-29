//! The words of a page as lines and segments. A segment is a run of words with
//! no wide gap and no drawn line between them.
use crate::layout::{Document, PageInput, Rect};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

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
    /// Goes on with the number of the word before: 649.63 after 25.
    pub tied: bool,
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
    pub pairs: Vec<Pair>,
    /// What the caption part of every segment means.
    pub meanings: Vec<Option<super::near::Meaning>>,
}

/// A place for an answer on a form, with the words of its caption and answer.
pub struct Pair {
    pub caption: Vec<usize>,
    pub value: Vec<usize>,
    pub section: Vec<u32>,
    /// The answer is given by ticking.
    pub ticks: bool,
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

/// Where a word that holds a caption and its value divides: NIF:501234567, No.4417.
fn halves(word: &str) -> Option<usize> {
    if word.contains('@') || word.contains("//") {
        return None;
    }
    let letters = |s: &str| s.chars().filter(|c| c.is_alphabetic()).count();
    if let Some((i, mark)) = word.char_indices().find(|(_, c)| matches!(c, ':' | '：')) {
        let (left, rest) = (&word[..i], &word[i + mark.len_utf8()..]);
        let begins = |c: char| c.is_alphanumeric() || "$€£(-".contains(c);
        return (letters(left) >= 2 && rest.starts_with(begins)).then_some(i + mark.len_utf8());
    }
    // A point divides only behind a word that is known to announce a number.
    let (left, rest) = word.rsplit_once('.')?;
    let digits = rest.len() >= 4 && rest.bytes().all(|b| b.is_ascii_digit());
    let announces = || super::text::announces(left);
    (digits && letters(left) >= 2 && announces()).then_some(left.len() + 1)
}

pub fn read(
    page: &PageInput,
    numbers: &[Vec<u32>],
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
    let parts: BTreeSet<u32> = numbers.iter().flat_map(|n| &n[1..]).copied().collect();
    let mut sheet = Sheet {
        number: page.number,
        words: vec![],
        segments: vec![],
        lines: vec![],
        heading: vec![],
        headings: vec![],
        pairs: vec![],
        meanings: vec![],
    };
    for (l, mut line) in lines.into_iter().enumerate() {
        line.sort_by(|&a, &b| page.words[a].bbox.x.total_cmp(&page.words[b].bbox.x));
        let first = sheet.segments.len();
        let mut last: Option<usize> = None;
        for i in line {
            let w = &page.words[i];
            // A second text layer, or bold made by printing twice.
            let twice = sheet.words.iter().rev().take(3).any(|b| {
                let across = right(&b.bbox).min(right(&w.bbox)) - b.bbox.x.max(w.bbox.x);
                let down = bottom(&b.bbox).min(bottom(&w.bbox)) - b.bbox.y.max(w.bbox.y);
                b.text == w.text
                    && across > 0.5 * b.bbox.w.min(w.bbox.w)
                    && down > 0.5 * b.bbox.h.min(w.bbox.h)
            });
            if twice {
                continue;
            }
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
            let pieces: Vec<&str> = match halves(&w.text) {
                Some(at) => vec![&w.text[..at], &w.text[at..]],
                None => vec![&w.text],
            };
            let letters = w.text.chars().count().max(1) as f32;
            let mut from = w.bbox.x;
            for (n, piece) in pieces.iter().enumerate() {
                let wide = w.bbox.w * piece.chars().count() as f32 / letters;
                let own = Rect {
                    x: from,
                    w: wide,
                    ..w.bbox
                };
                from += wide;
                let segment = &mut sheet.segments[id];
                segment.words.end = at + n + 1;
                segment.bbox = union(segment.bbox, &own);
                sheet.words.push(Word {
                    text: (*piece).to_owned(),
                    index: i as u32,
                    bbox: own,
                    size: w.size,
                    bold: bold(w.ink_font.unwrap_or(w.font)),
                    segment: id,
                    // An address of the web names nothing: invoices@example.com.
                    tokens: super::text::tokens(piece)
                        .into_iter()
                        .filter(|_| !w.text.contains('@') && !w.text.contains("www."))
                        .map(|t| vocabulary.id(t))
                        .collect(),
                    colon: piece.ends_with([':', '：']),
                    tied: n == 0 && parts.contains(&(i as u32)),
                });
            }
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
    sheet.meanings = (0..sheet.segments.len())
        .map(|s| {
            let words: Vec<&str> = sheet
                .caption(s)
                .map(|w| sheet.words[w].text.as_str())
                .collect();
            let letters = words
                .iter()
                .flat_map(|w| w.chars())
                .filter(|c| c.is_alphabetic())
                .count();
            (words.len() <= 10 && letters >= 2)
                .then(|| super::near::meaning(&words.join(" ")))
                .flatten()
        })
        .collect();
    sheet
}

impl Sheet {
    /// The words of a segment up to its first colon.
    pub fn caption(&self, segment: usize) -> Range<usize> {
        let words = self.segments[segment].words.clone();
        let end = words
            .clone()
            .find(|&w| self.words[w].colon)
            .map_or(words.end, |w| w + 1);
        words.start..end
    }

    /// Whether another number stands right under some words, as in a column.
    pub fn column(&self, words: &[usize]) -> bool {
        let Some(&first) = words.first() else {
            return false;
        };
        let area = words.iter().fold(self.words[first].bbox, |a, &w| {
            union(a, &self.words[w].bbox)
        });
        let size = self.words[first].size.max(4.);
        let line = self.segments[self.words[first].segment].line;
        let under = self
            .lines
            .iter()
            .skip(line + 1)
            .take(2)
            .flat_map(Clone::clone);
        under.into_iter().map(|s| &self.segments[s]).any(|s| {
            let print = &self.words[s.words.start..s.words.end];
            s.bbox.y - bottom(&area) < 2.6 * size
                && s.bbox.x < right(&area)
                && right(&s.bbox) > area.x
                && print.iter().all(|w| !w.text.contains(char::is_alphabetic))
                && print
                    .iter()
                    .any(|w| w.text.contains(|c: char| c.is_ascii_digit()))
        })
    }

    /// Attach the fields that the form reader found on this page.
    pub fn attach(&mut self, answers: &[super::Answer], vocabulary: &mut Vocabulary) {
        let at: BTreeMap<u32, usize> = self
            .words
            .iter()
            .enumerate()
            .map(|(i, w)| (w.index, i))
            .collect();
        let here = |words: &[u32]| {
            words
                .iter()
                .filter_map(|w| at.get(w).copied())
                .collect::<Vec<_>>()
        };
        for a in answers.iter().filter(|a| a.page == self.number) {
            let section = super::text::tokens(a.section.as_deref().unwrap_or(""))
                .into_iter()
                .map(|t| vocabulary.id(t))
                .collect::<Vec<_>>();
            let question = here(&a.caption_words);
            if a.options.is_empty() {
                if !question.is_empty() {
                    self.pairs.push(Pair {
                        value: here(&a.value_words),
                        caption: question,
                        section,
                        ticks: false,
                    });
                }
                continue;
            }
            // The label of the ticked box answers the question.
            let ticked: Vec<&super::Tick> = a.options.iter().filter(|o| o.ticked).collect();
            if !question.is_empty() && a.options.len() > 1 {
                let value = if let [one] = ticked[..] {
                    here(one.words.get(1..).unwrap_or(&[]))
                } else {
                    vec![]
                };
                self.pairs.push(Pair {
                    caption: question.clone(),
                    value,
                    section: section.clone(),
                    ticks: true,
                });
            }
            // Every box also answers for its own label.
            let mut around = section;
            around.extend(
                question
                    .iter()
                    .flat_map(|&w| self.words[w].tokens.iter().copied()),
            );
            for o in &a.options {
                let words = here(&o.words);
                if let [mark, label @ ..] = &words[..]
                    && !label.is_empty()
                {
                    self.pairs.push(Pair {
                        caption: label.to_vec(),
                        value: vec![*mark],
                        section: around.clone(),
                        ticks: true,
                    });
                }
            }
        }
    }
}
