use image::{DynamicImage, GrayImage};
use librarian_core::layout::{self, Font, Origin, PageInput, Rect, Word};
use std::collections::BTreeMap;

mod stroke;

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

struct Look {
    word: usize,
    size: f32,
    stroke: f32,
    slant: f32,
    letters: usize,
    dense: bool,
}

fn look(gray: &GrayImage, area: [u32; 4]) -> Option<(f32, f32)> {
    let [x0, y0, x1, y1] = area;
    let (cols, rows) = ((x1 - x0) as usize, (y1 - y0) as usize);
    if cols < 6 || rows < 6 {
        return None;
    }
    let mut levels = [0usize; 256];
    for y in y0..y1 {
        for x in x0..x1 {
            levels[usize::from(gray.get_pixel(x, y)[0])] += 1;
        }
    }
    let quantile = |share: f32| {
        let mut left = (share * (cols * rows) as f32) as usize;
        levels
            .iter()
            .position(|count| {
                let found = left < *count;
                left = left.saturating_sub(*count);
                found
            })
            .unwrap_or(255) as f32
    };
    let (dark, light) = (quantile(0.02), quantile(0.9));
    if light - dark < 60.0 {
        return None;
    }
    let level = (dark + light) / 2.0;
    let mut ink: Vec<bool> = Vec::with_capacity(cols * rows);
    for y in y0..y1 {
        let from = ink.len();
        ink.extend((x0..x1).map(|x| f32::from(gray.get_pixel(x, y)[0]) < level));
        let filled = ink[from..].iter().filter(|dark| **dark).count();
        if filled * 20 >= cols * 17 {
            ink[from..].fill(false);
        }
    }
    let at = |x: usize, y: usize| ink[y * cols + x];
    let (mut area, mut edges) = (0usize, 0usize);
    const LEANS: [f32; 7] = [-0.0524, 0.0, 0.0524, 0.1584, 0.2126, 0.2679, 0.3249];
    let spread = (rows as f32 * 0.4).ceil() as usize + 2;
    let mut columns = vec![vec![0u32; cols + 2 * spread]; LEANS.len()];
    for y in 0..rows {
        for x in 0..cols {
            if !at(x, y) {
                continue;
            }
            area += 1;
            edges += usize::from(x == 0 || !at(x - 1, y))
                + usize::from(x + 1 == cols || !at(x + 1, y))
                + usize::from(y == 0 || !at(x, y - 1))
                + usize::from(y + 1 == rows || !at(x, y + 1));
            for (lean, counts) in LEANS.iter().zip(&mut columns) {
                let moved = x as f32 - lean * (rows - y) as f32 + spread as f32;
                if let Some(count) = counts.get_mut(moved.round() as usize) {
                    *count += 1;
                }
            }
        }
    }
    if area < 20 || edges == 0 {
        return None;
    }
    let sharp = |counts: &[u32]| counts.iter().map(|c| f64::from(*c).powi(2)).sum::<f64>();
    let peak = |range: &[Vec<u32>]| range.iter().map(|c| sharp(c)).fold(0.0, f64::max);
    Some((
        2.0 * area as f32 / edges as f32,
        (peak(&columns[3..]) / peak(&columns[..3]).max(1.0)) as f32,
    ))
}

fn spread(looks: &[Look], score: impl Fn(&Look) -> f32, seed: f32, grow: f32) -> Vec<bool> {
    let mut chosen: Vec<bool> = looks
        .iter()
        .map(|look| look.letters >= 3 && score(look) >= seed)
        .collect();
    let joins = |look: &Look| {
        let level = if look.letters < 3 { 0.8 * grow } else { grow };
        score(look) >= level
    };
    for index in 1..looks.len() {
        chosen[index] |= chosen[index - 1] && joins(&looks[index]);
    }
    for index in (1..looks.len()).rev() {
        chosen[index - 1] |= chosen[index] && joins(&looks[index - 1]);
    }
    chosen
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

pub fn style(page: &mut PageInput, image: &DynamicImage, first: u32) {
    let gray = image.to_luma8();
    let (sx, sy) = (
        gray.width() as f32 / page.width,
        gray.height() as f32 / page.height,
    );
    let mut lines: BTreeMap<u32, Vec<Look>> = BTreeMap::new();
    for (index, word) in page.words.iter().enumerate().filter(|(_, w)| read(w)) {
        let letters = word.text.chars().filter(|c| c.is_alphanumeric()).count();
        let area = [
            ((word.bbox.x * sx) as u32).saturating_sub(1),
            ((word.bbox.y * sy) as u32).saturating_sub(1),
            ((word.bbox.right() * sx).ceil() as u32 + 1).min(gray.width()),
            ((word.bbox.bottom() * sy).ceil() as u32 + 1).min(gray.height()),
        ];
        if letters == 0 || area[0] >= area[2] || area[1] >= area[3] {
            continue;
        }
        let size = (word.size * sy).max(1.0);
        if let Some((stroke, slant)) = look(&gray, area) {
            lines.entry(word.line).or_default().push(Look {
                word: index,
                size,
                stroke,
                slant,
                letters,
                dense: word.text.chars().any(dense),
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
    if let Some(bold) = stroke::bold(&lines) {
        for (looks, bold) in lines.iter().zip(bold) {
            let italic = spread(looks, |look| look.slant, 1.03, 0.97);
            for ((look, bold), italic) in looks.iter().zip(bold).zip(italic) {
                page.words[look.word].font = first + u32::from(bold) + 2 * u32::from(italic);
            }
        }
    }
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
