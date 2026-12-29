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
        restored: None,
    })
}

struct Reach {
    up: f32,
    down: f32,
    /// Only the tail of a comma or of a `Q` hangs below the line.
    tail: bool,
}

fn reach(text: &str) -> Reach {
    if text.contains(square) {
        return Reach {
            up: 0.86,
            down: 0.08,
            tail: false,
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
    let (down, tail) = if any("gjpqy()[]{}|$@") {
        (0.21, false)
    } else if any(",;Q") {
        (0.12, true)
    } else {
        (0.0, false)
    };
    Reach { up, down, tail }
}

pub fn settle(words: &mut [Word], first: u32) {
    // Print that is worn has lost the tails of its commas, and a rule below an amount
    // can look like one. The size comes from the other words, and the height of the
    // line from the tops of the digits.
    let mut lines: BTreeMap<u32, Vec<f32>> = BTreeMap::new();
    let mut sure: Vec<(Rect, f32)> = Vec::new();
    let mut tails: BTreeMap<u32, Vec<(Rect, f32)>> = BTreeMap::new();
    for word in words.iter().filter(|word| fresh(word, first)) {
        let letters = word.text.chars().filter(|c| c.is_alphanumeric()).count();
        if letters < 2 || word.rotated {
            continue;
        }
        let reach = reach(&word.text);
        let size = word.bbox.h / (reach.up + reach.down);
        if reach.tail {
            tails.entry(word.line).or_default().push((word.bbox, size));
        } else {
            sure.push((word.bbox, size));
            lines.entry(word.line).or_default().push(size);
        }
    }
    for (line, held) in tails {
        lines.entry(line).or_insert_with(|| {
            let at = held[0].0;
            let mut near: Vec<(f32, f32)> = sure
                .iter()
                .filter(|(bbox, _)| (bbox.y - at.y).abs() < 6.0 * at.h)
                .map(|(bbox, size)| ((bbox.x - at.x).abs() + 4.0 * (bbox.y - at.y).abs(), *size))
                .collect();
            if near.len() < 4 {
                return held.iter().map(|(_, size)| *size).collect();
            }
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            near.truncate(9);
            near.into_iter().map(|(_, size)| size).collect()
        });
    }
    for sizes in lines.values_mut() {
        sizes.sort_by(f32::total_cmp);
    }
    for word in words.iter_mut().filter(|word| fresh(word, first)) {
        let Some(sizes) = lines.get(&word.line).filter(|_| !word.rotated) else {
            continue;
        };
        let size = sizes[sizes.len() / 2];
        let reach = reach(&word.text);
        let own = word.bbox.h / (reach.up + reach.down);
        if (0.6..=1.7).contains(&(own / size)) {
            word.size = size;
            word.baseline = if reach.tail {
                (word.bbox.y + reach.up * size).min(word.bbox.bottom())
            } else {
                word.bbox.bottom() - reach.down * size
            };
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
    let far = |edge: f32, limit: u32| (edge.ceil() as u32).saturating_add(1).min(limit);
    [
        ((word.bbox.x * sx) as u32).saturating_sub(1),
        ((word.bbox.y * sy) as u32).saturating_sub(1),
        far(word.bbox.right() * sx, gray.width()),
        far(word.bbox.bottom() * sy, gray.height()),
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

/// A word that the judge of bold and italic type can measure, its judgment of
/// both, and what it sees of the word.
pub type Seen = (usize, bool, bool, [f32; layout::FACE]);

pub fn seen(page: &PageInput, image: &DynamicImage) -> Vec<Seen> {
    let lines = looks(page, &image.to_luma8());
    let faces = weigh::faces(&lines).into_iter();
    let traits = weigh::traits(&lines).into_iter().flatten();
    let both = faces.zip(traits);
    both.map(|((word, bold, italic), traits)| (word, bold, italic, traits))
        .collect()
}

pub fn style(page: &mut PageInput, image: &DynamicImage, first: u32) {
    dress(page, image, first, false);
}

fn dress(page: &mut PageInput, image: &DynamicImage, first: u32, layered: bool) {
    let gray = image.to_luma8();
    let (sx, sy) = (
        gray.width() as f32 / page.width,
        gray.height() as f32 / page.height,
    );
    for word in page.words.iter_mut().filter(|word| read(word)) {
        let area = area(word, &gray, sx, sy);
        word.marks.highlight |= word.text.contains(char::is_alphanumeric)
            && area[0] < area[2]
            && area[1] < area[3]
            && highlighted(image, area);
    }
    for (word, bold, italic) in weigh::faces(&looks(page, &gray)) {
        page.words[word].font = first + u32::from(bold) + 2 * u32::from(italic);
    }
    // The text of an embedded layer is the source and stays as it is.
    if !layered {
        raised::mark(page, &gray, sx, sy);
    }
    let mut runs = super::raster::runs(&gray, false);
    runs.retain(|run| run.h <= (gray.height() as f32 / 250.0).max(5.0));
    let lines = runs
        .iter()
        .map(|run| Rect::new(run.x / sx, run.cy() / sy, run.w / sx, 0.0))
        .collect();
    let drawn = std::mem::replace(&mut page.rules, lines);
    let struck: Vec<bool> = page.words.iter().map(|w| w.marks.strikeout).collect();
    layout::mark_words(page, &[], &[]);
    for (word, before) in page.words.iter_mut().zip(struck) {
        let through = |run: &&Rect| {
            let (y, bounds) = (run.cy() / sy, &word.bbox);
            let shared = bounds.right().min(run.right() / sx) - bounds.x.max(run.x / sx);
            (bounds.y..bounds.bottom()).contains(&y) && 2.0 * shared > bounds.w
        };
        word.marks.strikeout &= before
            || !word.text.chars().any(barred)
                && runs
                    .iter()
                    .filter(through)
                    .any(|run| crosses(&gray, run, word.size * sy));
    }
    let sampled = std::mem::replace(&mut page.rules, drawn);
    // A scan can supply the same evidence through a fresh reading or an
    // embedded layer. Do not attach rules across mixed native/image areas.
    if page.rules.is_empty() && (layered || page.words.iter().all(|w| w.origin == Origin::Ocr)) {
        page.rules = transcript_rules(&page.words, &sampled);
    }
}

/// Whether a dark run through a word is a line of its own. A line also crosses the
/// white gaps between the letters. The strokes of heavy type that have grown together
/// do not.
fn crosses(gray: &GrayImage, run: &Rect, size: f32) -> bool {
    const GAPS: f32 = 0.12;
    let reach = ((0.25 * size) as u32).max(3);
    let (top, end) = (run.y as u32, run.bottom() as u32);
    let inked = |x: u32, from: u32, to: u32| {
        let mut rows = from..to.min(gray.height());
        rows.any(|y| gray.get_pixel(x, y)[0] < 150)
    };
    let columns = run.x as u32..(run.right() as u32).min(gray.width());
    let gaps = columns.filter(|&x| {
        let above = inked(x, top.saturating_sub(reach), top.saturating_sub(1));
        !above && !inked(x, end + 1, end + reach)
    });
    gaps.count() as f32 >= GAPS * run.w
}

// Three matching horizontal rules can bound a header and its records.
// A page frame, underlines and separators in running text need independent
// support from the transcript before they become layout evidence.
fn transcript_rules(words: &[Word], lines: &[Rect]) -> Vec<Rect> {
    // Same minimum width and endpoint tolerance as the open-sided tables
    // in the layout lattice. runs() bounds the source list to 512 strokes.
    let mut sets: Vec<Vec<Rect>> = Vec::new();
    for &line in lines.iter().filter(|r| r.finite() && r.w >= 40.) {
        if let Some(group) = sets
            .iter_mut()
            .find(|g| (g[0].x - line.x).abs() <= 3. && (g[0].right() - line.right()).abs() <= 3.)
        {
            group.push(line);
        } else {
            sets.push(vec![line]);
        }
    }
    let mut rules = Vec::new();
    for mut group in sets {
        if group.len() < 3 {
            continue;
        }
        group.sort_by(|a, b| a.y.total_cmp(&b.y));
        group.dedup_by(|a, b| (a.y - b.y).abs() <= 2.5);
        if group.len() < 3 {
            continue;
        }
        let first = group[0];
        let end = group[group.len() - 1].y;
        let mut inside: Vec<_> = words
            .iter()
            .filter(|w| {
                !w.rotated
                    && w.excluded.is_none()
                    && w.bbox.finite()
                    && (first.x..first.right()).contains(&w.bbox.cx())
                    && (first.y..end).contains(&w.bbox.cy())
                    && w.text.contains(char::is_alphanumeric)
            })
            .collect();
        inside.sort_by(|a, b| a.bbox.cy().total_cmp(&b.bbox.cy()));
        let mut lines = 0;
        let mut header = false;
        let mut gutters = [0_usize; 64];
        let mut rest = &mut inside[..];
        while let Some(first_word) = rest.first() {
            let level = first_word.bbox.cy();
            let height = first_word.bbox.h;
            let count = rest.partition_point(|w| w.bbox.cy() <= level + 0.5 * height);
            let (row, remaining) = rest.split_at_mut(count.max(1));
            rest = remaining;
            if level < group[1].y {
                header = true;
            }
            lines += 1;
            if row.len() < 2 || !row.iter().any(|w| w.text.contains(char::is_numeric)) {
                continue;
            }
            row.sort_by(|a, b| a.bbox.x.total_cmp(&b.bbox.x));
            // A gutter must be wider than ordinary interword spacing on
            // several rows. The bins count support only. No synthetic rule
            // is inserted at the estimated column position.
            let mut edge = row[0].bbox.right();
            for w in &row[1..] {
                if w.bbox.x - edge >= height.max(w.bbox.h) {
                    for (i, support) in gutters.iter_mut().enumerate() {
                        let x = first.x + (i as f32 + 0.5) * first.w / 64.;
                        *support += usize::from((edge..w.bbox.x).contains(&x));
                    }
                }
                edge = edge.max(w.bbox.right());
            }
        }
        if header && gutters.iter().any(|&n| n >= 3 && 2 * n >= lines) {
            rules.extend(group);
        }
    }
    rules
}

fn eligible(word: &Word) -> bool {
    word.hidden
        && word.size.is_finite()
        && word.size > 0.
        && word.bbox.w > 0.
        && word.bbox.h > 0.
        && word.excluded.is_none()
        && !word.rotated
        && word.bbox.finite()
        && word.origin == Origin::Native
}

pub(super) fn flat_layer(page: &PageInput) -> bool {
    if !(6..=4096).contains(&page.words.len()) || page.images.is_empty() {
        return false;
    }
    let area = page.width * page.height;
    if !area.is_finite() || area <= 0.0 || !page.images.iter().any(|r| r.w * r.h >= area * 0.5) {
        return false;
    }
    let count = page.words.iter().filter(|w| eligible(w)).count();
    count * 2 > page.words.len()
        && page
            .words
            .iter()
            .filter(|w| eligible(w))
            .map(|w| w.bbox.w * w.bbox.h)
            .sum::<f32>()
            < area * 1.5
}

// Treat the hidden transcript as coordinates on a disposable copy. Copy
// back style evidence and supported rules. Word visibility stays unchanged.
pub(super) fn layer(page: &mut PageInput, image: &DynamicImage, first: u32) {
    let mut sample = PageInput {
        width: page.width,
        height: page.height,
        words: page.words.iter().filter(|w| eligible(w)).cloned().collect(),
        ..Default::default()
    };
    for word in &mut sample.words {
        word.origin = Origin::OcrLayer;
        word.font = first;
    }
    dress(&mut sample, image, first, true);
    if page.rules.is_empty() {
        page.rules = sample.rules;
    }
    for (word, found) in page
        .words
        .iter_mut()
        .filter(|w| eligible(w))
        .zip(sample.words)
    {
        word.marks.highlight |= found.marks.highlight;
        word.marks.underline |= found.marks.underline;
        word.marks.strikeout |= found.marks.strikeout;
        if found.font != first {
            word.ink_font = Some(found.font);
        }
    }
}

// Sample across the full word. A marker leaves a bright, chromatic band
// behind dark strokes. Reject tinted paper and broad coloured panels by
// requiring clear paper on both sides of the line.
fn highlighted(image: &DynamicImage, [left, top, right, bottom]: [u32; 4]) -> bool {
    use image::GenericImageView;
    let height = bottom - top;
    let width = right - left;
    if height < 6 || width < 8 || top < height || bottom.saturating_add(height) >= image.height() {
        return false;
    }
    let sample = |x, y| {
        let [r, g, b, _] = image.get_pixel(x, y).0;
        let high = r.max(g).max(b);
        let low = r.min(g).min(b);
        (
            high >= 180 && high - low >= 70 && u16::from(r) + u16::from(g) + u16::from(b) >= 355,
            high < 135,
        )
    };
    let mut ink = 0;
    let mut tint = 0;
    let mut outside = 0;
    for col in 0..12 {
        let x = left + (2 * col + 1) * width / 24;
        for row in 0..6 {
            let y = top + (2 * row + 1) * height / 12;
            let (band, dark) = sample(x, y);
            ink += i32::from(dark);
            tint += i32::from(band);
        }
        outside += i32::from(sample(x, top - height).0) + i32::from(sample(x, bottom + height).0);
    }
    tint >= 36 && ink >= 3 && outside <= 3
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    #[test]
    fn amounts_with_a_worn_or_an_underlined_comma_stand_on_the_line_of_their_digits() {
        let word = |text: &str, line, x, h| Word {
            text: text.into(),
            line,
            bbox: Rect::new(x, 100.0, 20.0, h),
            origin: Origin::Ocr,
            confidence: 0.9,
            ..Default::default()
        };
        // The digits are 7.2 high. The comma of the second amount is lost, and the
        // box of the third takes in the rule below it.
        let mut words = vec![
            word("Second", 0, 10.0, 7.2),
            word("289", 1, 100.0, 7.2),
            word("289", 2, 130.0, 7.2),
            word("289", 3, 160.0, 7.2),
            word("44,649", 4, 190.0, 8.4),
            word("42,517", 5, 220.0, 7.2),
            word("17,281", 6, 250.0, 10.0),
        ];
        settle(&mut words, 0);
        for word in &words {
            assert!((word.baseline - 107.2).abs() < 0.01, "{}", word.text);
            assert!((word.size - 10.0).abs() < 0.01, "{}", word.text);
        }
    }

    #[test]
    fn scanned_rules_need_aligned_records_inside_the_frame() {
        let rules = [20., 40., 120.].map(|y| Rect::new(10., y, 200., 0.));
        let mut words = Vec::new();
        for y in [24., 48., 68., 88.] {
            for (x, text) in [(20., "Batch"), (130., "48.15")] {
                words.push(Word {
                    text: text.into(),
                    bbox: Rect::new(x, y, 40., 10.),
                    hidden: true,
                    size: 10.,
                    ..Default::default()
                });
            }
        }
        let image = DynamicImage::ImageRgb8(RgbImage::from_fn(225, 140, |x, y| {
            if (10..210).contains(&x) && matches!(y, 20 | 40 | 120) {
                Rgb([0; 3])
            } else {
                Rgb([255; 3])
            }
        }));
        let mut page = PageInput {
            width: 225.,
            height: 140.,
            words: words.clone(),
            ..Default::default()
        };
        layer(&mut page, &image, 2);
        assert_eq!(page.rules.len(), 3);
        let mut recognized = page.clone();
        recognized.rules.clear();
        for w in &mut recognized.words {
            w.origin = Origin::Ocr;
            w.hidden = false;
        }
        style(&mut recognized, &image, 2);
        assert_eq!(recognized.rules, page.rules);
        recognized.rules.clear();
        recognized.words[0].origin = Origin::Native;
        style(&mut recognized, &image, 2);
        assert!(recognized.rules.is_empty());
        recognized.words[0].origin = Origin::Ocr;
        for w in &mut recognized.words[2..] {
            w.rotated = true;
        }
        style(&mut recognized, &image, 2);
        assert!(recognized.rules.is_empty());
        let vector = Rect::new(12., 118., 80., 0.);
        page.rules = vec![vector];
        layer(&mut page, &image, 2);
        assert_eq!(page.rules, [vector]);
        assert!(transcript_rules(&words, &rules[1..]).is_empty());
        for word in words.iter_mut().skip(1).step_by(2) {
            word.bbox.x = 62.;
        }
        assert!(transcript_rules(&words, &rules).is_empty());
    }

    #[test]
    fn letters_that_have_grown_together_are_not_struck_out() {
        // Five letters as frames of 16 by 20 with a bar at half height.
        let word = |gap: u32, line: bool| {
            let mut image = GrayImage::from_pixel(120, 40, image::Luma([255]));
            for at in 0..5 {
                let left = 10 + at * (16 + gap);
                for (x, y) in (0..16).flat_map(|x| (0..20).map(move |y| (x, y))) {
                    if !(3..=12).contains(&x) || !(3..=16).contains(&y) || (9..11).contains(&y) {
                        image.put_pixel(left + x, 10 + y, image::Luma([0]));
                    }
                }
            }
            let width = 5 * 16 + 4 * gap;
            for x in 0..width * u32::from(line) {
                image.put_pixel(10 + x, 19, image::Luma([0]));
                image.put_pixel(10 + x, 20, image::Luma([0]));
            }
            crosses(&image, &Rect::new(10.0, 19.0, width as f32, 2.0), 28.0)
        };
        assert!(word(4, true) && !word(0, false));
    }

    #[test]
    fn marker_needs_text_and_local_colour() {
        let paper = Rgb([248, 248, 248]);
        let colour = Rgb([245, 238, 53]);
        let page = |background, letters| {
            DynamicImage::ImageRgb8(RgbImage::from_fn(64, 64, |x, y| {
                if !(20..40).contains(&y) {
                    background
                } else if letters && x % 5 == 0 {
                    Rgb([33, 33, 33])
                } else {
                    colour
                }
            }))
        };
        let area = [4, 21, 60, 39];
        assert!(highlighted(&page(paper, true), area));
        assert!(!highlighted(&page(paper, false), area));
        assert!(!highlighted(&page(colour, true), area));
    }

    #[test]
    fn recovered_styles_cannot_change_visibility_or_replace_source_words() {
        let mut page = PageInput {
            width: 64.,
            height: 64.,
            images: vec![Rect::new(0., 0., 64., 64.)],
            words: (0..8)
                .map(|n| Word {
                    text: format!("unit{n}"),
                    bbox: Rect::new(4., 4. + n as f32 * 7., 18., 6.),
                    size: 7.,
                    hidden: n != 0,
                    rotated: n == 1,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        assert!(flat_layer(&page));
        let original = page.words.clone();
        let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(64, 64, Rgb([250; 3])));
        layer(&mut page, &image, 1);
        assert_eq!(page.words.len(), original.len());
        for (was, now) in original.iter().zip(&page.words) {
            assert_eq!(was.text, now.text);
            assert_eq!(was.origin, now.origin);
            assert_eq!(was.hidden, now.hidden);
            assert_eq!(was.bbox, now.bbox);
            assert_eq!(was.font, now.font);
            assert_eq!(was.marks, now.marks);
        }
        for word in &mut page.words {
            word.hidden = false;
        }
        assert!(!flat_layer(&page));
    }
}
