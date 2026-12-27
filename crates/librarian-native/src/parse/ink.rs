use image::{DynamicImage, GrayImage};
use librarian_core::layout::{self, Font, Origin, PageInput, Rect, Word};
use std::collections::BTreeMap;

mod measure;
mod raised;
mod weigh;

use measure::{ink, measure};
use weigh::Look;

pub const FACES: [(&str, bool, bool); 4] = [
    ("ocr", false, false),
    ("ocr-bold", true, false),
    ("ocr-italic", false, true),
    ("ocr-bold-italic", true, true),
];

pub fn faces() -> impl Iterator<Item = Font> {
    FACES.iter().map(|(name, bold, italic)| Font {
        name: (*name).to_owned(),
        bold: *bold,
        italic: *italic,
        mono: false,
    })
}

struct Reach {
    up: f32,
    down: f32,
}

fn reach(text: &str) -> Reach {
    if text.contains(square) {
        return Reach {
            up: 0.86,
            down: 0.08,
        };
    }
    let any = |set: &str| text.contains(|c| set.contains(c));
    let tall = text.contains(|c: char| {
        c.is_uppercase() || c.is_ascii_digit() || (c.is_alphabetic() && !c.is_ascii())
    }) || any("bdfhkl()[]{}/|!?\"'“”‘’%$&#@");
    let up = if tall {
        0.72
    } else if any("tij") {
        0.64
    } else {
        0.48
    };
    let down = if any("gjpqy()[]{}|$@") {
        0.21
    } else if any(",;Q") {
        0.12
    } else {
        0.0
    };
    Reach { up, down }
}

pub fn settle(words: &mut [Word], first: u32) {
    let mut lines: BTreeMap<u32, Vec<f32>> = BTreeMap::new();
    for word in words.iter().filter(|word| fresh(word, first)) {
        let letters = word.text.chars().filter(|c| c.is_alphanumeric()).count();
        if letters >= 2 && !word.rotated {
            let reach = reach(&word.text);
            lines
                .entry(word.line)
                .or_default()
                .push(word.bbox.h / (reach.up + reach.down));
        }
    }
    for sizes in lines.values_mut() {
        sizes.sort_by(f32::total_cmp);
    }
    for word in words.iter_mut().filter(|word| fresh(word, first)) {
        let Some(sizes) = lines.get(&word.line).filter(|_| !word.rotated) else {
            continue;
        };
        let size = sizes[sizes.len() / 2];
        let own = word.bbox.h / (reach(&word.text).up + reach(&word.text).down);
        if (0.6..=1.7).contains(&(own / size)) {
            word.size = size;
            word.baseline = word.bbox.bottom() - reach(&word.text).down * size;
        }
    }
}

pub fn fresh(word: &Word, first: u32) -> bool {
    word.line >= first && matches!(word.origin, Origin::Ocr | Origin::OcrLayer)
}

fn read(word: &Word) -> bool {
    word.excluded.is_none()
        && !word.rotated
        && matches!(word.origin, Origin::Ocr | Origin::OcrLayer)
        && word.bbox.finite()
}

fn dense(c: char) -> bool {
    matches!(u32::from(c), 0x3400..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF)
}

fn square(c: char) -> bool {
    dense(c) || matches!(u32::from(c), 0x3040..=0x30FF)
}

fn barred(c: char) -> bool {
    matches!(u32::from(c), 0x0600..=0x07FF | 0x08A0..=0x0A7F | 0xFB50..=0xFEFC)
}

fn area(word: &Word, gray: &GrayImage, sx: f32, sy: f32) -> [u32; 4] {
    [
        ((word.bbox.x * sx) as u32).saturating_sub(1),
        ((word.bbox.y * sy) as u32).saturating_sub(1),
        ((word.bbox.right() * sx).ceil() as u32 + 1).min(gray.width()),
        ((word.bbox.bottom() * sy).ceil() as u32 + 1).min(gray.height()),
    ]
}

fn looks(page: &PageInput, gray: &GrayImage) -> Vec<Vec<Look>> {
    let (sx, sy) = (
        gray.width() as f32 / page.width,
        gray.height() as f32 / page.height,
    );
    let mut lines: BTreeMap<u32, Vec<Look>> = BTreeMap::new();
    for (index, word) in page.words.iter().enumerate().filter(|(_, w)| read(w)) {
        let count = |of: fn(char) -> bool| word.text.chars().filter(|c| of(*c)).count();
        let letters = count(char::is_alphanumeric);
        let area = area(word, gray, sx, sy);
        if letters == 0 || area[0] >= area[2] || area[1] >= area[3] {
            continue;
        }
        let size = (word.size * sy).max(1.0);
        if let Some(found) = ink(gray, area).and_then(|ink| measure(&ink, size)) {
            lines.entry(word.line).or_default().push(Look {
                word: index,
                size,
                letters,
                capitals: count(char::is_uppercase) as f32 / letters as f32,
                digits: count(char::is_numeric) as f32 / letters as f32,
                dense: word.text.chars().any(dense),
                width: word.bbox.w * sx / (letters as f32 * size),
                found,
            });
        }
    }
    let mut lines: Vec<Vec<Look>> = lines.into_values().collect();
    for looks in &mut lines {
        looks.sort_by(|a, b| {
            page.words[a.word]
                .bbox
                .x
                .total_cmp(&page.words[b.word].bbox.x)
        });
    }
    lines
}

pub fn style(page: &mut PageInput, image: &DynamicImage, first: u32) {
    let gray = image.to_luma8();
    let (sx, sy) = (
        gray.width() as f32 / page.width,
        gray.height() as f32 / page.height,
    );
    for (word, bold, italic) in weigh::faces(&looks(page, &gray)) {
        page.words[word].font = first + u32::from(bold) + 2 * u32::from(italic);
    }
    raised::mark(page, &gray, sx, sy);
    let lines = super::raster::runs(&gray, false)
        .into_iter()
        .filter(|run| run.h <= (gray.height() as f32 / 250.0).max(5.0))
        .map(|run| Rect::new(run.x / sx, run.cy() / sy, run.w / sx, 0.0))
        .collect();
    let drawn = std::mem::replace(&mut page.rules, lines);
    let struck: Vec<bool> = page.words.iter().map(|w| w.marks.strikeout).collect();
    layout::mark_words(page, &[], &[]);
    for (word, before) in page.words.iter_mut().zip(struck) {
        word.marks.strikeout &= before || !word.text.chars().any(barred);
    }
    page.rules = drawn;
}
