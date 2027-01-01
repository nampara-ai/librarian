use image::{DynamicImage, GrayImage};
use librarian_core::layout::{self, Font, Origin, PageInput, Rect, Word};
use std::collections::BTreeMap;

mod crossing;
mod measure;
mod stroke;
mod weigh;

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
    word.excluded.is_none()
        && word.line >= first
        && matches!(word.origin, Origin::Ocr | Origin::OcrLayer)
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
    matches!(u32::from(c), 0x0600..=0x07FF | 0x08A0..=0x0A7F | 0xA8E0..=0xA8FF | 0xFB50..=0xFEFC)
}

fn area(word: &Word, gray: &GrayImage, sx: f32, sy: f32) -> [u32; 4] {
    let bounds = word.scan_bounds();
    let far = |edge: f32, limit: u32| (edge.ceil() as u32).saturating_add(1).min(limit);
    [
        ((bounds.x * sx) as u32).saturating_sub(1),
        ((bounds.y * sy) as u32).saturating_sub(1),
        far(bounds.right() * sx, gray.width()),
        far(bounds.bottom() * sy, gray.height()),
    ]
}

// Compare each word with words of similar size on its page. Limit
// both the total sample area and the number of neighborhoods.
fn faces_from_ink(page: &PageInput, gray: &GrayImage) -> Vec<(usize, bool, bool)> {
    use weigh::Look;
    if !(20..=4096).contains(&page.words.len()) {
        return Vec::new();
    }
    let mut remaining = 8_000_000_u64;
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
        let size = (word.size * sy).max(1.);
        let pixels = u64::from(area[2] - area[0]) * u64::from(area[3] - area[1]);
        if !size.is_finite() || pixels > 262_144 || pixels > remaining {
            return Vec::new();
        }
        remaining -= pixels;
        if let Some(found) = measure::ink(gray, area).and_then(|ink| measure::measure(&ink, size)) {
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
    weigh::faces(&lines)
}

pub fn style(page: &mut PageInput, image: &DynamicImage, first: u32, tilt: Option<f32>) {
    page.scan_frame = Some(librarian_core::layout::ScanFrame {
        width_px: image.width(),
        height_px: image.height(),
        deskew_degrees: tilt.unwrap_or(0.),
    });
    measure(page, image, first, stroke::Boxes::Recognized);
}

fn measure(page: &mut PageInput, image: &DynamicImage, first: u32, boxes: stroke::Boxes) {
    let gray = image.to_luma8();
    let (sx, sy) = (
        gray.width() as f32 / page.width,
        gray.height() as f32 / page.height,
    );
    let classified = faces_from_ink(page, &gray);
    let mut marks = Vec::new();
    let mut lines: BTreeMap<u32, Vec<Look>> = BTreeMap::new();
    for (index, word) in page.words.iter().enumerate().filter(|(_, w)| read(w)) {
        let letters = word.text.chars().filter(|c| c.is_alphanumeric()).count();
        let area = area(word, &gray, sx, sy);
        if letters == 0 || area[0] >= area[2] || area[1] >= area[3] {
            continue;
        }
        if highlighted(image, area) {
            marks.push(index);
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
    for index in marks {
        page.words[index].marks.highlight = true;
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
    if !classified.is_empty() {
        // A local shear can be an artifact of a skewed scan. Require
        // agreement between the type model and the neighboring strokes
        // before carrying italic emphasis into the transcript.
        let mut leaning = vec![false; page.words.len()];
        if stroke::bold(&lines, boxes).is_some() {
            for looks in &lines {
                for (look, italic) in looks
                    .iter()
                    .zip(spread(looks, |look| look.slant, 1.03, 0.97))
                {
                    leaning[look.word] = italic;
                }
            }
        }
        for (word, bold, italic) in classified {
            page.words[word].font =
                first + u32::from(bold) + 2 * u32::from(italic && leaning[word]);
        }
    } else if let Some(bold) = stroke::bold(&lines, boxes) {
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
    let pastels = marker_fills(page, image, sx, sy);
    let original: Vec<_> = page.words.iter().map(|w| w.marks).collect();
    // Measure a partial strike before the general rule pass. That pass
    // unions its whole-word flags with these marks and preserves a
    // measured prefix even when a rule overlaps most of the word.
    if matches!(boxes, stroke::Boxes::Recognized) {
        crossing::observe(page, &gray, sx, sy);
    }
    layout::mark_words(page, &pastels, &[]);
    for (word, prior) in page.words.iter_mut().zip(original) {
        // A small OCR repair can trigger this raster pass on an otherwise
        // native page. A headline inside a legacy font can look exactly
        // like a deletion and the extracted bytes may be plain ASCII.
        // Keep native marks from the PDF, including explicit annotations.
        if !read(word) {
            word.marks = prior;
        } else {
            word.marks.strikeout &= prior.strikeout || !word.text.chars().any(barred);
        }
    }
    let sampled = std::mem::replace(&mut page.rules, drawn);
    // A scan can supply the same evidence through a fresh reading or an
    // embedded layer. Do not attach rules across mixed native/image areas.
    if page.rules.is_empty()
        && (matches!(boxes, stroke::Boxes::Transcript)
            || page.words.iter().all(|w| w.origin == Origin::Ocr))
    {
        page.rules = transcript_rules(&page.words, &sampled);
    }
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
    measure(&mut sample, image, first, stroke::Boxes::Transcript);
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

// A pastel marker over a scan may be an independent PDF fill. Test the
// printed rectangle, not an expanded OCR box containing white margins.
// A narrow coloured fill with dark glyphs still needs word coverage at
// both ends (layout::mark_words). This path never renders another page.
fn marker_fills(page: &PageInput, image: &DynamicImage, sx: f32, sy: f32) -> Vec<Rect> {
    use image::GenericImageView;

    if image.width() == 0
        || image.height() == 0
        || page.fills.is_empty()
        || page.fills.len() > 6_000
        || !page.words.iter().any(read)
        || page.fills.len().saturating_mul(page.words.len()) > 4_000_000
    {
        return Vec::new();
    }

    let coloured = |band: &Rect| {
        if !band.finite()
            || band.x < 0.0
            || band.y < 0.0
            || band.right() > page.width
            || band.bottom() > page.height
            || band.h * sy < 6.0
            || band.w * sx < 8.0
        {
            return false;
        }
        let mut ink = 0;
        let mut paper = 0;
        let mut edges = 0;
        for col in 0..24 {
            let x = (band.x + (col as f32 + 0.5) * band.w / 24.0) * sx;
            let mut coloured_column = 0;
            for row in 0..8 {
                let y = (band.y + (row as f32 + 0.5) * band.h / 8.0) * sy;
                let [r, g, b, _] = image
                    .get_pixel(
                        (x as u32).min(image.width() - 1),
                        (y as u32).min(image.height() - 1),
                    )
                    .0;
                let high = r.max(g).max(b);
                let low = r.min(g).min(b);
                if high >= 185 && low >= 118 && high - low >= 16 {
                    paper += 1;
                    coloured_column += 1;
                }
                if high < 135 {
                    ink += 1;
                }
            }
            if coloured_column >= 3 && !(4..20).contains(&col) {
                edges += 1;
            }
        }
        paper >= 96 && ink >= 3 && edges >= 6
    };
    page.fills.iter().filter(|r| coloured(r)).copied().collect()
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
        style(&mut recognized, &image, 2, None);
        assert_eq!(recognized.rules, page.rules);
        recognized.rules.clear();
        recognized.words[0].origin = Origin::Native;
        style(&mut recognized, &image, 2, None);
        assert!(recognized.rules.is_empty());
        recognized.words[0].origin = Origin::Ocr;
        for w in &mut recognized.words[2..] {
            w.rotated = true;
        }
        style(&mut recognized, &image, 2, None);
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
